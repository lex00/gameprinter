//! `gp theme element`: the records of a theme's pictures that are not a
//! pose's (docs/theme-kit.md, "Elements"; docs/formats/element.md; GitHub
//! issue 101; gp_mcp::element).
//!
//! - `check` gives every picture file the theme's art.txt draws one class:
//!   a pose's, a recipe (its record's source and steps, run again, give the
//!   file's pixels), differs, recorded or changed (by hash, where the
//!   record could not be run or with `--no-build`), adopted, adopted and
//!   changed, or none. It writes nothing.
//! - `show` prints one element's record.
//! - `adopt` writes an adopted record for pictures that have none: the
//!   shipped file's hash and size, and why gp cannot make it again.
//! - `keep` writes the decision that adopted pictures are kept as shipped
//!   into their records, a `[kept]` table and nothing else.
//! - `build` runs records' sources and steps ([`crate::theme_ops`],
//!   [`crate::theme_script`]) and says how each output compares with the
//!   file; with `--write` it writes the files and the hashes.
//! - `new` writes a record to fill in.
//! - `repoint` names in records the picture a pose has picked now, where
//!   an input `pose:CELL@SHA` names an earlier one
//!   ([`crate::theme_element_repoint`]).
//! - `generate`, `candidates` and `approve` make a prompt record's picture
//!   on an image model, list what was made and take one into the theme
//!   ([`crate::theme_element_item`]).
//!
//! The theme is `GAME/themes/NAME/theme` in the games checkout and its
//! records are in `GAME/themes/NAME-src/elements`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Subcommand, ValueEnum};
use gp_evidence::Paths;
use gp_mcp::element::{self, Prompt, Record, Source, Step};
use gp_present::art::{ArtRules, OnRule};
use serde::Serialize;
use serde_json::json;

use crate::Outcome;
use crate::theme_fit_large::{MADE_FROM, MadeKind, copies_cells, fitted_names, made_lines};
use crate::theme_ops::{self, Diff, Pictures};
use gp_theme::pix::Rgba;

/// Why a picture is adopted, as `--why` takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum WhyArg {
    /// Made or edited by hand.
    Hand,
    /// Made by a script gp does not run.
    Script,
    /// Nothing kept says how it was made.
    Lost,
}

impl WhyArg {
    fn why(self) -> element::Why {
        match self {
            WhyArg::Hand => element::Why::Hand,
            WhyArg::Script => element::Why::Script,
            WhyArg::Lost => element::Why::Lost,
        }
    }
}

/// What an adopted picture is to the theme, as `--class` takes it: the
/// record's `class` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ClassArg {
    /// A thing of the game with a look of its own.
    Item,
    /// A piece other pictures are made of or laid from.
    Block,
}

impl ClassArg {
    fn class(self) -> element::Class {
        match self {
            ClassArg::Item => element::Class::Item,
            ClassArg::Block => element::Class::Block,
        }
    }
}

#[derive(Subcommand)]
pub enum ElementCmd {
    /// Give every picture file a theme's art.txt draws one class, by the
    /// element records in the theme's source folder
    /// (GAME/themes/THEME-src/elements): pose (fitted from a pose's cell,
    /// or a fit's copy of a pose's part; its record is the pose's), recipe
    /// (a record's source and steps, run again now, give the file's
    /// pixels), differs (they give other pixels: with how many, their
    /// share, the mean difference, and each input or script whose bytes
    /// changed since the record was built), recorded or changed (the
    /// record could not be run, or --no-build: its sha256 is the file's,
    /// or is not), adopted (a record says gp cannot make it again, and its
    /// hash is the file's), adopted and changed, or none (no record). No
    /// script is run unless --run-scripts is given: without it a record
    /// with a script step is not run, its pictures are recorded or changed
    /// by their hashes, and its scripts are listed with their sha256.
    /// Prints the count of each class, then the files of each class but
    /// pose, the theme's picture files nothing draws, the records that
    /// feed a line art.txt no longer has, the inputs and scripts changed
    /// since a build, and what is wrong with any record. Exits 0; with
    /// --strict, 1 when a picture is none, differs, changed, or adopted
    /// and changed, or a record can't be read, has a fault or can't be
    /// built. Writes nothing, but for a run with --run-scripts: for each
    /// record whose scripts it ran and whose every output equals its
    /// file, it adds a line of proof to elements/proved/ID.jsonl in the
    /// source folder (the sha256 of the record, each script, each input
    /// and each output, gp's version and when), which gp theme catalogue
    /// and gp progress read to count the record without running it; a
    /// run that differs while a proof holds adds a line that ends it.
    Check {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// Only the pictures of this element's record.
        #[arg(long, value_name = "ID")]
        only: Option<String>,
        /// Exit 1 when a picture has no record, a rebuild gives other
        /// pixels, a record's hash is not its file's, or a record can't
        /// be read, has a fault or can't be built.
        #[arg(long)]
        strict: bool,
        /// Exit 1 when a picture art.txt draws has no record, a pose's or
        /// an element's (class none), whatever else is so: every picture
        /// of a theme has a record (GitHub issue 178). The pictures with
        /// none are listed after the counts.
        #[arg(long)]
        records: bool,
        /// Run no record: class by the records' hashes alone (recorded,
        /// changed), which is fast.
        #[arg(long, conflicts_with = "run_scripts")]
        no_build: bool,
        /// Run the records' script steps too: each script, a file kept in
        /// the theme's source folder, in a folder of its own that holds
        /// only its declared inputs. Without it no script is run. From a
        /// tool it needs the person's yes.
        #[arg(long)]
        run_scripts: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt and the pictures), in place
        /// of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// One element's record as its file keeps it
    /// (GAME/themes/THEME-src/elements/ID.toml): where its pixels came
    /// from (a prompt with its model, references and layers, shapes gp
    /// draws, other pictures, or a file adopted as it ships), its steps,
    /// the files it writes with their sha256, and its approval; then
    /// anything wrong with the record. Writes nothing.
    Show {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Write an adopted record for pictures of a theme that have none: a
    /// record that says gp cannot make the picture again, with each
    /// file's sha256 and size as the theme ships it and the art.txt lines
    /// it feeds, so `gp theme element check` names a later change to it.
    /// FILE is a picture as art.txt names it (art/NAME.png);
    /// --all-unrecorded takes every picture `check` calls none. One
    /// record a file, named by the file, or one record for all of them
    /// with --id; --class and --note are written to each record. Refused
    /// for a pose's picture, a picture a record already names, a file
    /// art.txt does not draw, and an id that has a record. --plan FILE
    /// takes the records from a JSON file in place of the arguments: a
    /// list of groups, or an object with a `groups` list, each group
    /// `id`, `files`, `why` and, where it has them, `made_by`, `class`
    /// and `note`; any other key of a group is ignored and named once.
    /// Every group is checked before anything is written, an id or a file
    /// given twice refused too, and when a group is refused nothing is
    /// written, each refusal is listed with its group and the exit is 1.
    /// Without --write it writes nothing: it lists the records it would
    /// write. With it, it writes them to GAME/themes/THEME-src/elements
    /// and changes no file that is there.
    Adopt {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The pictures, as art.txt names them (art/NAME.png).
        #[arg(value_name = "FILE")]
        files: Vec<String>,
        /// One record of this name for all the files.
        #[arg(long, value_name = "ID")]
        id: Option<String>,
        /// Why gp cannot make it again (default: script when --made-by
        /// names a file kept in the source folder, else lost).
        #[arg(long, value_enum)]
        why: Option<WhyArg>,
        /// What made it: a script's path in the source folder, whose
        /// sha256 is kept when the file is there, or words.
        #[arg(long, value_name = "TEXT")]
        made_by: Option<String>,
        /// What the picture is to the theme, the record's `class`, which
        /// `gp theme catalogue` reads (default: none, an adopted picture
        /// of no known class).
        #[arg(long, value_enum)]
        class: Option<ClassArg>,
        /// Words about it, the record's `note`.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// Every picture art.txt draws that has no record and is no
        /// pose's.
        #[arg(long)]
        all_unrecorded: bool,
        /// A JSON file of groups, one record each: a list, or an object
        /// with a `groups` list, of `{"id", "files", "why", "made_by",
        /// "class", "note"}` (the last three optional).
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["files", "id", "why", "made_by", "class", "note", "all_unrecorded"]
        )]
        plan: Option<PathBuf>,
        /// Write the records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt and the pictures), in place
        /// of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Adopt a whole theme as it ships, with one keep verdict (decision 16
    /// of GitHub issue 170, issue 214): an adopted record for every
    /// picture art.txt draws that has no record, a pose's picture too
    /// when the source folder keeps no pose run (pose-run/poses), each
    /// named by its file as `adopt` names one, with the file's sha256,
    /// size and art.txt lines, and each with the same `[kept]` table
    /// (by, at, why). `check --records` then passes. Refused, with
    /// nothing written: an empty --why, a day that is not YYYY-MM-DD, and
    /// a theme where nothing lacks a record. Without --write it writes
    /// nothing: it lists the records it would write and their count.
    /// With it, it writes them to GAME/themes/THEME-src/elements and
    /// changes no file that is there.
    AdoptShipped {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// Why it is kept as shipped, in words: each record's `kept.why`.
        #[arg(long, value_name = "TEXT")]
        why: String,
        /// Who decided, a word (default: owner).
        #[arg(long, value_name = "WHO")]
        by: Option<String>,
        /// The day of the decision, as YYYY-MM-DD (default: today, UTC).
        #[arg(long, value_name = "DATE")]
        at: Option<String>,
        /// Write the records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt and the pictures), in place
        /// of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Record the decision that adopted pictures are kept as the theme
    /// ships them and counted, not made again: write a `[kept]` table
    /// (`by`, who decided; `at`, the day; `why`, in words) at the end of
    /// each named element's adopted record, and nothing else. ID is an
    /// element by its record's name. `gp theme catalogue` then gives its
    /// pictures the state kept, and `gp progress GAME/THEME` counts them
    /// done. Refused for an element with no record, a record that is not
    /// adopted (gp makes it again), one that is kept already, an id given
    /// twice, and a picture whose file is not the bytes its record
    /// names: that one is adopted and changed, and is not kept. --plan
    /// FILE takes the elements from a JSON file in place of the
    /// arguments: a list of groups, or an object with a `groups` list,
    /// the shape `gp theme element adopt --plan` takes, of which each
    /// group's `id` and, where it has them, `why`, `by` and `at` are
    /// read; any other key is ignored and named once. --why, --by and
    /// --at, when given, hold for every group in place of its own, and a
    /// group whose `why` is `hand`, `script` or `lost`, an adopt plan's
    /// word for what made the picture, is refused unless --why says why
    /// it is kept. Every element is checked before anything is written,
    /// and when one is refused nothing is written, each refusal is
    /// listed and the exit is 1. Without --write it writes nothing: it
    /// lists the records it would mark. With it, it adds the table's
    /// lines at the end of those record files in
    /// GAME/themes/THEME-src/elements and changes no line that is there;
    /// the decision is the owner's, so from a tool --write needs the
    /// person's yes.
    Keep {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The elements, by their records' names.
        #[arg(value_name = "ID")]
        ids: Vec<String>,
        /// Why it is kept as shipped, in words: the record's `kept.why`.
        #[arg(long, value_name = "TEXT")]
        why: Option<String>,
        /// Who decided, a word (default: owner).
        #[arg(long, value_name = "WHO")]
        by: Option<String>,
        /// The day of the decision, as YYYY-MM-DD (default: today, UTC).
        #[arg(long, value_name = "DATE")]
        at: Option<String>,
        /// A JSON file of groups, one element each: a list, or an object
        /// with a `groups` list, of `{"id", "why", "by", "at"}` (the last
        /// three optional where the arguments give them).
        #[arg(long, value_name = "FILE", conflicts_with = "ids")]
        plan: Option<PathBuf>,
        /// Write the table into the records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (the pictures), in place of
        /// GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Make elements again from their records: run each record's source
    /// (a drawing of shapes, other pictures of the theme, or a prompt's
    /// kept result; no paid call is ever made) and its steps, and say
    /// for each output whether it equals the theme's file or how it
    /// differs (pixels, their share, the mean difference of a channel).
    /// No script is run unless --run-scripts is given: without it a
    /// record with a script step is skipped, with or without --write,
    /// and its scripts are listed with their sha256. With no ID, every
    /// record, an element after the elements it takes pictures from. An
    /// adopted record is skipped, and a drawing with a rounded_rect or
    /// an arc is refused by name. Without
    /// --write it writes nothing. With it, it writes each output that
    /// differs to the theme, and into the record each output's sha256 and
    /// size and each input's and script's sha256 as they are now; a
    /// `stage_piece` line that had the output's old size gets the new one.
    /// Exits 1 when a record could not be built.
    Build {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The elements, by their records' names (default: all).
        #[arg(value_name = "ID")]
        ids: Vec<String>,
        /// Write the files and the records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// Run the records' script steps too: each script, a file kept in
        /// the theme's source folder, in a folder of its own that holds
        /// only its declared inputs. Without it a record with a script
        /// step is skipped. From a tool it needs the person's yes.
        #[arg(long)]
        run_scripts: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt and the pictures), in place
        /// of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Name in element records the picture a pose has picked now, where
    /// an input `pose:CELL@SHA` (a derived source's input or a script
    /// step's) names an earlier one: what `gp theme element check` says
    /// of a record whose pose was approved again (GitHub issue 128). For
    /// each record named (default: all) it lists each such input with the
    /// hash the record names and the hash of the pose's pick, read from
    /// the source folder's pose-run/poses/CELL.toml. Without --write it
    /// writes nothing. With it, it puts the new hash in place of the old
    /// in each such input's `from` in the record's file
    /// (GAME/themes/THEME-src/elements/ID.toml) and changes no other
    /// byte: every comment, the order and the spacing stay, and so does
    /// the input's `sha256`, which is the hash of what the record was
    /// last built from. It builds no picture and runs no script: it
    /// prints the `gp theme element build` and `gp theme element check`
    /// commands to run next, for the records it changed and the records
    /// that take a picture from them. Refused, with nothing written and
    /// exit 1: an input whose pose has no record there, or no approved
    /// pick; a pick whose picture the source folder does not keep; a
    /// record that can't be read; and a record whose text names the
    /// input in a way that can't be changed in place. A reference of a
    /// prompt source is what a call sent and is never changed. From a
    /// tool --write needs the person's yes.
    Repoint {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The elements, by their records' names (default: all).
        #[arg(value_name = "ID")]
        ids: Vec<String>,
        /// Write the records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        /// Nothing of it is read here; the commands printed name it.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Write a new element's record for a person to fill in
    /// (GAME/themes/THEME-src/elements/ID.toml): derived (one input and
    /// one step), drawn (a canvas and one fill), script (a script step
    /// with one output) or prompt (an object an image model draws on a
    /// flat key-colour background: words that ask for that background,
    /// and the steps key, cut object 1, fit_box and pad, which land any
    /// result in one box of one canvas; --like FILE takes the canvas and
    /// the box from a picture the theme ships, and --outline with it
    /// sends that picture's silhouette for the model to fill), with an
    /// output for each
    /// --out, its sha256 all zeros until `gp theme element build --write`
    /// or `gp theme element approve --write` sets it. Each --shown-with
    /// PICTURE@DX,DY adds a `[[shown_with]]` table: a picture of the theme
    /// the first output is shown with when a person judges it, placed
    /// from the output's top left. Refused for an id that has a record.
    /// Without --write it prints the record and writes nothing.
    New {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element's name: lower-case letters, digits, `-`, `_`, `.`.
        id: String,
        /// What the record starts as.
        #[arg(long, value_enum)]
        kind: KindArg,
        /// A file it writes, as art.txt names it (default: art/ID.png, or
        /// --like's file). Repeatable.
        #[arg(long, value_name = "FILE")]
        out: Vec<String>,
        /// With --kind prompt: a picture the theme ships, as art.txt
        /// names it, whose size is the record's canvas and whose solid
        /// pixels' box is where the steps land the object.
        #[arg(long, value_name = "FILE")]
        like: Option<String>,
        /// With --like: the record sends that picture's silhouette as
        /// @outline (a reference from outline:theme:FILE, which gp draws
        /// from the file when the call is made), so the model fills the
        /// shape the theme's picture has.
        #[arg(long)]
        outline: bool,
        /// A picture of the theme the record's first output is shown with
        /// when a person judges it, as PICTURE@DX,DY: the picture's top
        /// left against the output's, in the theme's pixels
        /// (pieces/handle.png@-42,15). Written as a `[[shown_with]]`
        /// table. Repeatable.
        #[arg(long, value_name = "PICTURE@DX,DY", allow_hyphen_values = true)]
        shown_with: Vec<String>,
        /// Write the record. Without it, the record is only printed.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt, for the lines each file
        /// feeds), in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Make a prompt record's picture on an image model, as a pose's is
    /// made: compose its prompt (its own words, and with a scene the
    /// theme's look, the scene's setting and the text of each reference
    /// sent), send it with the record's references through the paid path
    /// of `gp theme generate` (the theme's run folder's ledger, the same
    /// checks and refusals; a reference that is the original game's own
    /// art is refused), and keep each result as a candidate: a line in
    /// GAME/themes/THEME-src/elements/ID.candidates.jsonl with the model,
    /// settings, prompt as sent, references by sha256, layer versions,
    /// call and task, and the picture as elements/kept/SHA.png. The
    /// record's steps are then run on each result, the outputs kept
    /// under elements/built/ID/SHA (never the theme), and each measured
    /// against the picture the theme has (its solid box and the share of
    /// silhouette in common); one under the record's `[fit]` is marked.
    /// It never changes the record or the theme. --dry-run prints the
    /// prompt, the references, the calls and their credits and makes no
    /// call; a paid run needs --yes.
    Generate {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// The models to make it on, one call each (default: the
        /// record's own). Comma-separated or repeated.
        #[arg(long, value_delimiter = ',', value_name = "MODEL")]
        models: Vec<String>,
        /// How many results to make on each model.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=8))]
        count: u32,
        /// Print the prompt, the references, the calls and the credits;
        /// make no call.
        #[arg(long)]
        dry_run: bool,
        /// Spend without asking on the terminal: the person paying has
        /// agreed to the dry run's estimate.
        #[arg(long)]
        yes: bool,
        /// The most credits this run may spend.
        #[arg(long, value_name = "CREDITS")]
        budget: Option<u32>,
        /// The theme's run folder (its ledger and prompt layers), in
        /// place of $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
        /// The API's address.
        #[arg(long, default_value = crate::theme_runway::API)]
        api: String,
        #[arg(long, default_value_t = 2000, hide = true)]
        poll_ms: u64,
    },
    /// The candidates made for a prompt record, oldest first: each with
    /// its round, model, credits, sha256, whether its picture is still
    /// kept, what the record's steps built of it, and its fit against the
    /// theme's picture, marked where it is under the record's `[fit]`;
    /// and which one is approved. Under a candidate that is under the
    /// `[fit]` with its object as wide as the theme's picture's and
    /// shorter, or as tall and narrower, a line names `by = "stretch"` of
    /// the fit_box step as the way to fill the box, with the ratio it
    /// would stretch the object by. With --rebuild it runs the record's
    /// steps as they are now on each candidate's kept picture again,
    /// measures the fit again and lists what each line says against what
    /// the steps give now, so a changed step is judged on results already
    /// paid for; it makes no call and runs no script. With --rebuild
    /// --write it replaces the built outputs beside each changed
    /// candidate (elements/built/ID/SHA) and the outputs, not_built and
    /// fit of its line, with the stamp of the steps it was built with
    /// (steps_sha, which tells a not_built from an older record), and
    /// nothing else: not the line's picture, model,
    /// prompt or call, no kept picture, the record or the theme. A
    /// candidate whose picture is not kept is left as it is and named.
    /// With --in-place FILE it draws one output in place and writes that
    /// one picture to FILE, a PNG: the theme's file with the pictures the
    /// record's `[[shown_with]]` tables name, and beside it --candidate
    /// built by the record's steps with the same pictures, at the game's
    /// size and four times larger on a flat backdrop, which is the
    /// picture the pose editor's page shows; a picture that is not there
    /// is named and the rest is drawn. It runs no script and writes
    /// nothing else. Without --write and --in-place it writes nothing.
    Candidates {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// Run the record's steps as they are now on each kept candidate
        /// picture again and list the old fit against the new.
        #[arg(long)]
        rebuild: bool,
        /// With --rebuild: replace the built outputs beside each
        /// candidate and the fit on its line.
        #[arg(long, requires = "rebuild")]
        write: bool,
        /// Draw one output in place, old beside new, and write the
        /// picture to this file.
        #[arg(long, value_name = "FILE", conflicts_with = "rebuild")]
        in_place: Option<PathBuf>,
        /// With --in-place: the candidate drawn beside the theme's file,
        /// by its sha256 or the start of it, or `rN` for its round.
        /// Without it the theme's file is drawn alone.
        #[arg(long, value_name = "SHA", requires = "in_place")]
        candidate: Option<String>,
        /// With --in-place: the output drawn, as the record names its
        /// file (default: the record's first).
        #[arg(long, value_name = "FILE", requires = "in_place")]
        output: Option<String>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// With --rebuild or --in-place: the theme's theme/ folder, whose
        /// pictures are read, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Take one candidate of a prompt record into the theme: run the
    /// record's steps on its kept picture and list each output against
    /// the theme's file. Without --write it writes nothing. With it, it
    /// writes each output that differs to the theme, and into the record
    /// each output's sha256 and size, `[approved]`, and the source as the
    /// candidate's call sent it (model, ratio, quality, prompt, call,
    /// result, each reference's sha256, the layers' versions), so the
    /// record alone is the recipe and `gp theme element check` says
    /// recipe. The candidate is the newest one built, or --candidate.
    Approve {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// The candidate, by its sha256 or the start of it, or `rN` for
        /// its round.
        #[arg(long, value_name = "SHA")]
        candidate: Option<String>,
        /// Write the files and the record. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Move and scale one candidate of a prompt record by hand (GitHub
    /// issue 142): its outputs are built again by the record's steps and
    /// then moved --by DX,DY pixels of the output (x right, y down) after
    /// its solid pixels' box is scaled --scale percent about its middle, on
    /// a canvas of the output's size, what goes past an edge cut off. The
    /// nudge given is the whole of it, not a step: --by 0,0 --scale 100
    /// takes it away. With --write it is kept on the candidate's line, and
    /// its built pictures are written; APPROVE then carries it to the
    /// record's source, and the record's build applies it. No call is
    /// made, and neither the record nor the theme is changed.
    Nudge {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// The candidate, by its sha256 or the start of it, or `rN` for
        /// its round.
        #[arg(long, value_name = "SHA")]
        candidate: String,
        /// The move, in pixels of the output: right and down.
        #[arg(long, value_name = "DX,DY", value_parser = parse_by, allow_hyphen_values = true, default_value = "0,0")]
        by: [i32; 2],
        /// The scale of the output's solid pixels' box about its middle,
        /// in percent.
        #[arg(long, value_name = "PERCENT", default_value_t = 100)]
        scale: u32,
        /// Write the candidate's line and its built pictures. Without it,
        /// a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, whose pictures a fit is measured
        /// against, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Grow a room piece's border (GitHub issue 142): more canvas on each
    /// side given, in screen pixels, and the rooms place it as much the
    /// other way, so every pixel drawn stays where the game draws it. It
    /// changes the record (the `pad` step that makes the output, the
    /// output's size, its shown-with pictures), art.txt (the piece's
    /// `stage_piece` size and each `#+ room_at` that places it, a mirrored
    /// cell mirroring the move) and the theme's file of it, padded, and
    /// builds each candidate again. --to-fit CANDIDATE grows by what that
    /// candidate's nudge cuts off. A piece drawn by its size (room_fill,
    /// room_box, room_run, room_mask), by room_react or under, or in a list
    /// of pieces is refused. Without --write it says what it would change.
    Grow {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// The output, as the record names its file (default its first).
        #[arg(long, value_name = "FILE")]
        output: Option<String>,
        /// Screen pixels more on the left.
        #[arg(long, default_value_t = 0)]
        left: u32,
        /// Screen pixels more at the top.
        #[arg(long, default_value_t = 0)]
        top: u32,
        /// Screen pixels more on the right.
        #[arg(long, default_value_t = 0)]
        right: u32,
        /// Screen pixels more at the bottom.
        #[arg(long, default_value_t = 0)]
        bottom: u32,
        /// Grow by what this candidate's nudge cuts off, by its sha256 or
        /// the start of it, or `rN`, in place of the four sides.
        #[arg(long, value_name = "SHA", conflicts_with_all = ["left", "top", "right", "bottom"])]
        to_fit: Option<String>,
        /// Another theme folder to change the same way (the page's copy).
        /// Repeatable.
        #[arg(long, value_name = "DIR")]
        copy: Vec<PathBuf>,
        /// Write the changes. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// The game's own picture of one output of an element, as a pose has
    /// its original: for a room piece (a `stage_piece` line of art.txt),
    /// the screen's own pixels where the first room rule that names the
    /// piece first draws it, painted from the screen's cells in your own
    /// lift of the game (the romset --rom names, else the one in
    /// $GP_ROM_DIR), at the screen's size and the piece's own way round.
    /// It is kept in the theme's run folder alone
    /// (RUN/element-originals, with what cut it beside it), never in the
    /// theme or its source folder, and is read from there while art.txt's
    /// room rules are the same. A record sends it with a reference from
    /// `orig:FILE` (as @orig) and its silhouette with one from
    /// `outline:orig:FILE`. With -o it also writes the picture, or with
    /// --outline its silhouette in black on white, to FILE, which must be
    /// outside every repository. When gp finds no original it says why
    /// and exits 1.
    Original {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The element, by its record's name.
        id: String,
        /// Also write the picture to this file, outside every repository.
        #[arg(short = 'o', long = "out", value_name = "FILE")]
        out: Option<PathBuf>,
        /// With -o: write the original's silhouette, black on white at
        /// its own size, in place of the original.
        #[arg(long, requires = "out")]
        outline: bool,
        /// The output whose original it is, as the record names its file
        /// (default: the record's first).
        #[arg(long, value_name = "FILE")]
        output: Option<String>,
        /// The romset to lift (default: the one in $GP_ROM_DIR the game
        /// accepts).
        #[arg(long, value_name = "ROM")]
        rom: Option<PathBuf>,
        /// The theme's run folder, where the original is kept, in place
        /// of $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder (art.txt, whose room rules place the
        /// piece), in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
}

/// What a new record starts as, as `--kind` takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum KindArg {
    /// Made from other pictures by steps.
    Derived,
    /// Drawn by gp: a canvas of one colour.
    Drawn,
    /// Made by a kept script gp runs.
    Script,
    /// Drawn by an image model, then landed in a box by gp's steps.
    Prompt,
}

/// The folders a command reads: the theme's `theme/` and its source
/// folder, in the games checkout unless named.
pub(crate) struct Folders {
    pub(crate) theme: PathBuf,
    pub(crate) src: PathBuf,
}

/// The folder of the source where an output that nothing draws or reads
/// is kept in place of the theme folder (GitHub issue 241):
/// `THEME-src/elements/unshipped/FILE`.
pub(crate) const UNSHIPPED: &str = "unshipped";

/// Where an output that nothing draws or reads is kept: under the source,
/// at its name in the theme.
pub(crate) fn unshipped_path(f: &Folders, file: &str) -> PathBuf {
    f.src.join("elements").join(UNSHIPPED).join(file)
}

/// An output's file as the commands read it: the theme's file when there
/// is one, else the source's unshipped copy when there is one, else the
/// theme's (not there).
pub(crate) fn output_file(f: &Folders, file: &str) -> PathBuf {
    let shipped = f.theme.join(file);
    let kept = unshipped_path(f, file);
    if !shipped.is_file() && inside(file) && kept.is_file() {
        kept
    } else {
        shipped
    }
}

/// Where an output is written: the theme's file when it [`ships`], else
/// the source's unshipped copy.
pub(crate) fn output_dest(f: &Folders, file: &str, ships: bool) -> PathBuf {
    if ships {
        f.theme.join(file)
    } else {
        unshipped_path(f, file)
    }
}

/// The files of the theme folder something draws or reads: each picture
/// art.txt's rules name, each scene file they name with its pictures, and
/// each `theme:FILE` and `element:ID#FILE` that a record of the source
/// reads.
pub(crate) fn used_files(f: &Folders) -> BTreeSet<String> {
    let mut used = crate::theme_look::drawn_files(&f.theme);
    fn froms(v: &serde_json::Value, out: &mut BTreeSet<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    if let (true, Some(s)) = (k == "from", x.as_str()) {
                        if let Some(file) = s.strip_prefix("theme:") {
                            out.insert(file.to_owned());
                        } else if let Some((_, file)) =
                            s.strip_prefix("element:").and_then(|r| r.split_once('#'))
                        {
                            out.insert(file.to_owned());
                        }
                    }
                    froms(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| froms(x, out)),
            _ => {}
        }
    }
    for r in element::read_all(&f.src).0 {
        if let Ok(v) = serde_json::to_value(&r) {
            froms(&v, &mut used);
        }
    }
    used
}

/// Whether an output goes into the theme folder: it feeds a line of
/// art.txt, or the theme draws or reads its file. One that does neither
/// (a large picture other pictures are cut from by a script, a scene's
/// sample) would ship in every download and be loaded by nothing, so it
/// is kept under the source ([`unshipped_path`]).
pub(crate) fn ships(o: &element::Output, used: &BTreeSet<String>) -> bool {
    !o.feeds.is_empty() || used.contains(&o.file)
}

pub(crate) fn folders(
    game: &str,
    theme: &str,
    theme_dir: Option<&PathBuf>,
    src: Option<&PathBuf>,
) -> Result<Folders> {
    let themes = || -> Result<PathBuf> {
        let games = crate::theme_template::games_root().ok_or_else(|| {
            anyhow!("no games checkout found: run it there, set GP_GAMES_DIR, or give --theme-dir and --src")
        })?;
        Ok(games.join(game).join("themes"))
    };
    Ok(Folders {
        theme: match theme_dir {
            Some(d) => d.clone(),
            None => themes()?.join(theme).join("theme"),
        },
        src: match src {
            Some(d) => d.clone(),
            None => themes()?.join(format!("{theme}-src")),
        },
    })
}

const POSE: &str = "pose";
const RECIPE: &str = "recipe";
const DIFFERS: &str = "differs";
const RECORDED: &str = "recorded";
const CHANGED: &str = "changed";
const ADOPTED: &str = "adopted";
const ADOPTED_CHANGED: &str = "adopted, changed";
const NONE: &str = "none";
/// The classes, in the order they are counted, when the records are run.
const CLASSES: [&str; 8] = [
    POSE,
    RECIPE,
    DIFFERS,
    RECORDED,
    CHANGED,
    ADOPTED,
    ADOPTED_CHANGED,
    NONE,
];
/// The classes with `--no-build`, where no record is run.
const HASH_CLASSES: [&str; 6] = [POSE, RECORDED, CHANGED, ADOPTED, ADOPTED_CHANGED, NONE];
/// The classes --strict fails on.
const STRICT: [&str; 4] = [DIFFERS, CHANGED, ADOPTED_CHANGED, NONE];

/// One picture file art.txt draws, with its class.
#[derive(Debug, Clone, Serialize)]
struct Entry {
    file: String,
    class: &'static str,
    /// The element whose record names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    element: Option<String>,
    /// The sha256 the record keeps for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    recorded: Option<String>,
    /// The file's sha256 now; None when the file is not there.
    sha256: Option<String>,
    /// How the record's rebuild differs from the file, for `differs`.
    #[serde(skip_serializing_if = "Option::is_none")]
    diff: Option<Diff>,
    /// The rebuild's size, then the file's, when they are not the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    sizes: Option<[[u32; 2]; 2]>,
    /// For `differs`: each input or script of the record whose bytes
    /// changed since it was built.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    since: Vec<String>,
    /// Its record has a script step and was not run, since no
    /// `--run-scripts` was given: the class is by the record's hash.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    script_not_run: bool,
    /// For a record with a script step that was not run: when a run of
    /// `--run-scripts` proved it equal, while that proof holds
    /// ([`crate::theme_proof`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    proved: Option<String>,
    /// Why the proof it has does not hold.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    proof_stale: Vec<String>,
}

/// A theme's pictures by class, and what else `check` says.
struct Inventory {
    entries: Vec<Entry>,
    /// Picture files in the theme folder that art.txt does not draw.
    undrawn: Vec<String>,
    /// Records that feed a line art.txt no longer has.
    stale: Vec<String>,
    /// What is wrong with the records, a record that can't be built
    /// included.
    problems: Vec<String>,
    /// Each input or script whose bytes changed since its record was
    /// built, as `ID: what`.
    since: Vec<String>,
    /// The scripts of the records not run for want of `--run-scripts`.
    scripts: Vec<ScriptToRun>,
    /// Each record with a script step that was run, and whether every
    /// output it made equals its file.
    script_runs: Vec<(String, bool)>,
    records: Vec<Record>,
    /// art.txt's lines, each as its words.
    lines: Vec<Vec<String>>,
    /// Whether the source folder keeps a pose run (`pose-run/poses`), the
    /// records of the theme's poses. A theme adopted whole has none, and
    /// its poses' pictures have an adopted record each (GitHub issue 214).
    pose_run: bool,
}

/// The picture files a pose's fit drew: each a `pic` rule draws for a game
/// picture made-from.txt names under a `cell` line, each a `#+ with` rule
/// draws for one a fit copied to another name (`placed NAME with`), and
/// each a `pic` rule draws for a fit's plain copy of a pose's part under
/// another entity's name.
///
/// A plain `placed NAME` line is written by a fit for such a copy and by
/// `gp theme look cut` for a picture of the theme's own. The `fit` lines
/// tell them apart: a fit names every picture it drew there, its copies
/// too, and a cut takes the name it writes off them. So a `placed` name a
/// `fit` line still holds is a fit's copy, a pose's picture.
fn pose_files(rules: &ArtRules, made: &str) -> BTreeSet<String> {
    let (mut cells, mut held): (BTreeSet<String>, BTreeSet<String>) = Default::default();
    let fitted = fitted_names(made);
    for l in made_lines(made) {
        match l.kind {
            MadeKind::Cell { .. } => cells.extend(l.names),
            MadeKind::PlacedWith(_) => held.extend(l.names),
            MadeKind::Placed => cells.extend(l.names.into_iter().filter(|n| fitted.contains(n))),
            _ => {}
        }
    }
    let body = |n: &str| n.split_once('@').map_or(n, |(b, _)| b).to_owned();
    let named = |set: &BTreeSet<String>, n: &str| set.contains(n) || set.contains(&body(n));
    let mut out = BTreeSet::new();
    for p in plain_pics(rules) {
        if named(&cells, &p.build) {
            out.insert(p.art.art.clone());
        }
    }
    for w in &rules.with_figure {
        if let OnRule::Pic(p) = &w.rule
            && (named(&cells, &p.build) || named(&held, &p.build))
        {
            out.insert(p.art.art.clone());
        }
    }
    out
}

/// The `pic` rules that draw a game picture wherever it is shown.
fn plain_pics(rules: &ArtRules) -> impl Iterator<Item = &gp_present::art::ArtPic> {
    rules
        .pics
        .iter()
        .chain(rules.region_pics.iter().map(|(_, p)| p))
        .chain(rules.on_screen.iter().filter_map(|o| match &o.rule {
            OnRule::Pic(p) => Some(p),
            _ => None,
        }))
}

/// The files of plain `placed` names no `fit` line holds that are still a
/// fit's copies: a made-from.txt written before fits kept `fit` lines
/// can't say who placed a name, so such a picture is a pose's when its
/// file is byte for byte a pose's picture (a part copied with no cut of
/// its own). `poses` are the files [`pose_files`] found.
fn older_copies(
    theme: &std::path::Path,
    rules: &ArtRules,
    made: &str,
    poses: &BTreeSet<String>,
) -> BTreeSet<String> {
    let placed: BTreeSet<String> = made_lines(made)
        .into_iter()
        .filter(|l| l.kind == MadeKind::Placed)
        .flat_map(|l| l.names)
        .collect();
    let files: BTreeSet<&String> = plain_pics(rules)
        .filter(|p| placed.contains(&p.build) && !poses.contains(&p.art.art))
        .map(|p| &p.art.art)
        .collect();
    if files.is_empty() {
        return BTreeSet::new();
    }
    let hash = |file: &String| fs::read(theme.join(file)).ok().map(|b| element::sha_of(&b));
    let of_poses: BTreeSet<String> = poses.iter().filter_map(hash).collect();
    files
        .into_iter()
        .filter(|f| hash(f).is_some_and(|h| of_poses.contains(&h)))
        .cloned()
        .collect()
}

/// Whether `p` is a path inside a folder: its parts, with no `..`.
pub(crate) fn inside(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.split('/').any(|x| x == ".." || x.is_empty())
}

/// The file an input's `from` names: `theme:FILE` is the theme's file as
/// it is now, `element:ID#FILE` the file element ID writes as it is now
/// (the theme's, or the source's unshipped copy when only that is there:
/// [`output_file`], GitHub issue 263), `pose:CELL@SHA` a picture of the
/// pose's the source folder keeps, `file:PATH` a file of the source
/// folder.
pub(crate) fn from_file(f: &Folders, from: &str) -> Result<PathBuf, String> {
    let bad = || format!("{from:?} is not element:ID#FILE, pose:CELL@SHA, theme:FILE or file:PATH");
    let (kind, rest) = from.split_once(':').ok_or_else(bad)?;
    match kind {
        "theme" if inside(rest) => Ok(f.theme.join(rest)),
        "element" => match rest.split_once('#') {
            Some((_, file)) if inside(file) => Ok(output_file(f, file)),
            _ => Err(bad()),
        },
        "file" if inside(rest) => Ok(f.src.join(rest)),
        "pose" => {
            let (cell, sha) = rest
                .split_once('@')
                .filter(|(c, s)| inside(c) && inside(s))
                .ok_or_else(bad)?;
            let run = gp_mcp::pose::source_run(&f.src);
            [
                run.join("poses").join(cell).join(format!("{sha}.png")),
                run.join("kept").join(format!("{sha}.png")),
                element::kept(&f.src).join(format!("{sha}.png")),
            ]
            .into_iter()
            .find(|p| p.is_file())
            .ok_or_else(|| {
                format!(
                    "{from}: {} keeps no picture {sha}.png of that pose (pose-run/poses/{cell}, pose-run/kept, elements/kept)",
                    f.src.display()
                )
            })
        }
        _ => Err(bad()),
    }
}

/// An input's file read: its bytes' sha256 and its picture.
fn read_input(f: &Folders, from: &str) -> Result<(String, Vec<u8>, Rgba), String> {
    let p = from_file(f, from)?;
    let bytes = fs::read(&p).map_err(|e| format!("{from}: {}: {e}", p.display()))?;
    // The picture from the bytes just read, not from a second read of
    // the file, in `Rgba::load`'s words when it does not read.
    let img = if p.extension().is_some_and(|e| e == "pix") {
        Rgba::load(&p)
    } else {
        Rgba::from_png(&bytes).map_err(|e| format!("{}: {e}", p.display()))
    }
    .map_err(|e| format!("{from}: {e}"))?;
    Ok((element::sha_of(&bytes), bytes, img))
}

/// `what changed since the build: recorded SHA, now SHA`, or nothing when
/// the record's hash is the one now or it kept none.
fn changed_since(what: &str, recorded: &str, now: &str) -> Option<String> {
    (recorded != element::UNKNOWN && recorded != now).then(|| {
        format!(
            "{what} changed since the build: recorded {}, now {}",
            short(recorded),
            short(now)
        )
    })
}

/// What an input `pose:CELL@SHA` says when its pose has another picked
/// picture now than the one it names (GitHub issue 124): the record pins
/// the earlier pick by its hash, whose kept picture reads equal, so
/// without this nothing said the record is built from a picture the pose
/// no longer has. The pose is read from the source folder's `pose-run`,
/// where an approval's patch brings its record; nothing is said for a
/// pose with no record there or no picked picture.
fn pose_moved(f: &Folders, what: &str, from: &str) -> Option<String> {
    let (cell, sha) = from.strip_prefix("pose:")?.split_once('@')?;
    let now = gp_mcp::pose::read(&gp_mcp::pose::source_run(&f.src), cell)?.picked;
    (!now.is_empty() && now != sha).then(|| {
        format!(
            "{what}: pose {cell} has another picked picture now: the record names {}, the pose's is {}. Next: gp theme element repoint with --write names pose:{cell}@{now} in the record, and then the record is built again",
            short(sha),
            short(&now)
        )
    })
}

/// What running one record gave: its pictures by name, and what of its
/// inputs is not as it was when the record was built.
pub(crate) struct Built {
    pub(crate) pictures: Pictures,
    /// Each input or script whose bytes are not the record's.
    since: Vec<String>,
    /// A derived source's inputs' sha256 now, in their order.
    inputs_now: Vec<String>,
    /// For each script step, by its place among the steps: the script's
    /// sha256 now, and its inputs' (None for a picture of the record's
    /// own, which has no file).
    scripts_now: BTreeMap<usize, (String, Vec<Option<String>>)>,
}

/// The flag that lets `check` and `build` run a record's script steps.
const RUN_SCRIPTS: &str = "--run-scripts";

/// A script a record's step names, which `--run-scripts` would run.
#[derive(Debug, Clone, Serialize)]
struct ScriptToRun {
    element: String,
    /// The step, counted from 1.
    step: usize,
    /// The script's path from the source folder; the step's `run` words
    /// where none of them is a file there.
    script: String,
    /// The file's sha256 now; None when it can't be read.
    sha256: Option<String>,
    /// For a card that asks before it runs: `runs the script ...`.
    says: String,
}

impl ScriptToRun {
    /// Its line in a list: `ID: step N runs PATH (sha256 SHA)`.
    fn line(&self) -> String {
        match &self.sha256 {
            Some(sha) => format!(
                "{}: step {} runs {} (sha256 {sha})",
                self.element, self.step, self.script
            ),
            None => format!("{}: step {}: {}", self.element, self.step, self.script),
        }
    }
}

/// A record with a script step, read and not run: what of its inputs and
/// scripts is not as it was when the record was built, and its scripts.
pub(crate) struct NotRun {
    since: Vec<String>,
    scripts: Vec<ScriptToRun>,
}

/// One record's source and steps, run.
pub(crate) enum Build {
    /// Not run, and why: an adopted record.
    Skipped(String),
    /// Not run: it has a script step and no `--run-scripts` was given.
    NotRun(NotRun),
    /// It can't be run, and why.
    Failed(String),
    Built(Box<Built>),
}

/// What a record with a script step says with no script run: the files
/// it names are read and hashed, and no process is started.
fn not_run(f: &Folders, r: &Record) -> NotRun {
    let mut since = Vec::new();
    let mut scripts = Vec::new();
    if let Source::Derived(d) = &r.source {
        for i in &d.inputs {
            if let Ok((sha, ..)) = read_input(f, &i.from) {
                since.extend(changed_since(
                    &format!("input {} ({})", i.name, i.from),
                    &i.sha256,
                    &sha,
                ));
                since.extend(pose_moved(
                    f,
                    &format!("input {} ({})", i.name, i.from),
                    &i.from,
                ));
            }
        }
    }
    for (at, step) in r.steps.iter().enumerate() {
        let Step::Script {
            run,
            script_sha256,
            inputs,
            ..
        } = step
        else {
            continue;
        };
        match crate::theme_script::script_now(&f.src, run) {
            Ok((path, sha)) => {
                since.extend(changed_since(
                    &format!("the script {path} (step {})", at + 1),
                    script_sha256,
                    &sha,
                ));
                scripts.push(ScriptToRun {
                    element: r.id.clone(),
                    step: at + 1,
                    says: format!(
                        "runs the script {path} (sha256 {sha}) of element {}, step {}, as `{}`",
                        r.id,
                        at + 1,
                        run.join(" ")
                    ),
                    script: path,
                    sha256: Some(sha),
                });
            }
            Err(e) => scripts.push(ScriptToRun {
                element: r.id.clone(),
                step: at + 1,
                says: format!(
                    "would run `{}` for element {}, step {}, which fails: {e}",
                    run.join(" "),
                    r.id,
                    at + 1
                ),
                script: e,
                sha256: None,
            }),
        }
        for i in inputs.iter().filter(|i| !i.from.starts_with("picture:")) {
            if let Ok((sha, ..)) = read_input(f, &i.from) {
                since.extend(changed_since(
                    &format!("step {}'s input {} ({})", at + 1, i.name, i.from),
                    &i.sha256,
                    &sha,
                ));
                since.extend(pose_moved(
                    f,
                    &format!("step {}'s input {} ({})", at + 1, i.name, i.from),
                    &i.from,
                ));
            }
        }
    }
    NotRun { since, scripts }
}

/// Runs a record: its source's picture (a drawing's shapes, a prompt's
/// kept result, a derived source's inputs), then its steps, a script step
/// in a folder of its own ([`crate::theme_script`]) and only with
/// `run_scripts`: without it a record that has one is read and not run
/// ([`not_run`]), so no process is started. No call to a model is made,
/// and nothing of the theme or its source folder is written.
pub(crate) fn build_record(f: &Folders, r: &Record, run_scripts: bool) -> Build {
    if matches!(r.source, Source::Adopted(_)) {
        return Build::Skipped("adopted: gp can't make it again".to_owned());
    }
    if let Some(w) = element::problems(r).first() {
        return Build::Failed(format!("its record has something wrong: {w}"));
    }
    if !run_scripts && r.steps.iter().any(|s| matches!(s, Step::Script { .. })) {
        return Build::NotRun(not_run(f, r));
    }
    let mut since = Vec::new();
    let mut inputs = Pictures::new();
    let mut inputs_now = Vec::new();
    let start: Option<Rgba> = match &r.source {
        Source::Adopted(_) => None,
        Source::Drawn(d) => {
            if d.draw.is_empty() {
                None
            } else {
                match theme_ops::draw(d.canvas, &d.draw) {
                    Ok(img) => Some(img),
                    Err(e) => return Build::Failed(e),
                }
            }
        }
        Source::Prompt(p) => {
            if p.result == element::UNKNOWN {
                return Build::Failed(
                    "it has no approved candidate yet: `gp theme element generate` makes candidates and `gp theme element approve` takes one".to_owned(),
                );
            }
            let kept = element::kept(&f.src).join(format!("{}.png", p.result));
            let bytes = match fs::read(&kept) {
                Ok(b) => b,
                Err(_) => {
                    return Build::Failed(format!(
                        "{}: {} is not there, and gp makes no call to get it again",
                        if r.approved.is_some() {
                            "its approved candidate's picture is gone"
                        } else {
                            "its prompt's result is not kept"
                        },
                        kept.display()
                    ));
                }
            };
            if element::sha_of(&bytes) != p.result {
                return Build::Failed(format!(
                    "{} is not the picture its name says: its sha256 is {}",
                    kept.display(),
                    short(&element::sha_of(&bytes))
                ));
            }
            match Rgba::from_png(&bytes) {
                Ok(img) => Some(img),
                Err(e) => return Build::Failed(format!("{}: {e}", kept.display())),
            }
        }
        Source::Derived(d) => {
            let mut first = None;
            for i in &d.inputs {
                let (sha, _, img) = match read_input(f, &i.from) {
                    Ok(x) => x,
                    Err(e) => return Build::Failed(format!("input {}: {e}", i.name)),
                };
                since.extend(changed_since(
                    &format!("input {} ({})", i.name, i.from),
                    &i.sha256,
                    &sha,
                ));
                since.extend(pose_moved(
                    f,
                    &format!("input {} ({})", i.name, i.from),
                    &i.from,
                ));
                inputs_now.push(sha);
                first.get_or_insert_with(|| img.clone());
                inputs.insert(i.name.clone(), img);
            }
            first
        }
    };
    let mut scripts_now = BTreeMap::new();
    let mut script = |step: &Step, named: &Pictures| -> Result<Vec<(String, Rgba)>, String> {
        let Step::Script {
            run,
            script_sha256,
            timeout_s,
            env,
            inputs,
            outputs,
        } = step
        else {
            return Err("not a script step".to_owned());
        };
        let at = r
            .steps
            .iter()
            .position(|s| std::ptr::eq(s, step))
            .unwrap_or(0);
        let (path, sha) = crate::theme_script::script_now(&f.src, run)?;
        since.extend(changed_since(
            &format!("the script {path} (step {})", at + 1),
            script_sha256,
            &sha,
        ));
        let mut given = Vec::new();
        let mut now = Vec::new();
        for i in inputs {
            let bytes = match i.from.strip_prefix("picture:") {
                Some(name) => {
                    now.push(None);
                    named
                        .get(name)
                        .ok_or_else(|| format!("its input {}: no picture {name:?}", i.name))?
                        .png()
                }
                None => {
                    let (sha, bytes, _) =
                        read_input(f, &i.from).map_err(|e| format!("its input {}: {e}", i.name))?;
                    since.extend(changed_since(
                        &format!("step {}'s input {} ({})", at + 1, i.name, i.from),
                        &i.sha256,
                        &sha,
                    ));
                    since.extend(pose_moved(
                        f,
                        &format!("step {}'s input {} ({})", at + 1, i.name, i.from),
                        &i.from,
                    ));
                    now.push(Some(sha));
                    bytes
                }
            };
            given.push((i.name.clone(), bytes));
        }
        scripts_now.insert(at, (sha, now));
        crate::theme_script::run_script(
            &f.src,
            &crate::theme_script::Script {
                run,
                timeout_s: *timeout_s,
                env,
                outputs,
            },
            &given,
            None,
        )
    };
    // A record with no script step runs nothing outside gp.
    let ran = if r.steps.iter().any(|s| matches!(s, Step::Script { .. })) {
        theme_ops::run_with(&r.steps, start.as_ref(), &inputs, &mut script)
    } else {
        theme_ops::run(&r.steps, start.as_ref(), &inputs)
    };
    // An approved candidate's nudge by hand is applied to each output, as
    // its candidate's outputs were built (GitHub issue 142).
    let ran = ran.map(|mut pictures| {
        if let Source::Prompt(Prompt { nudge: Some(n), .. }) = &r.source {
            let froms: BTreeSet<&String> = r.outputs.iter().map(|o| &o.from).collect();
            for from in froms {
                if let Some(p) = pictures.get_mut(from) {
                    *p = theme_ops::nudge(p, n.by, n.scale);
                }
            }
        }
        pictures
    });
    match ran {
        Err(e) => Build::Failed(e),
        Ok(pictures) => match r.outputs.iter().find(|o| !pictures.contains_key(&o.from)) {
            Some(o) => Build::Failed(format!(
                "output {} is from {:?}, a picture its source and steps did not make",
                o.file, o.from
            )),
            None => Build::Built(Box::new(Built {
                pictures,
                since,
                inputs_now,
                scripts_now,
            })),
        },
    }
}

/// The art.txt lines a file feeds: each line that names it, by the line's
/// words before the file's name.
pub(crate) fn feeds_of(lines: &[Vec<String>], file: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in lines {
        if let Some(at) = w.iter().position(|x| x == file) {
            let f = w[..at].join(" ");
            if !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

/// Whether art.txt still has the line a feed names for a file.
fn fed(lines: &[Vec<String>], file: &str, feed: &str) -> bool {
    let want: Vec<&str> = feed.split_whitespace().collect();
    lines.iter().any(|w| {
        w.len() > want.len() && w[want.len()] == file && w.iter().zip(&want).all(|(a, b)| a == b)
    })
}

/// What `inventory` does with the records: whether it runs them, and for
/// which element alone.
#[derive(Clone, Copy)]
struct Run<'a> {
    build: bool,
    /// Whether a record's script steps are run too.
    run_scripts: bool,
    only: Option<&'a str>,
}

/// No record run: the classes by hash.
const BY_HASH: Run = Run {
    build: false,
    run_scripts: false,
    only: None,
};

fn inventory(f: &Folders, run: Run) -> Result<Inventory> {
    let art = f.theme.join("art.txt");
    let text = fs::read_to_string(&art)
        .with_context(|| format!("{}: a theme's theme/ folder has art.txt", art.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art.display()))?;
    let lines: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split_whitespace().map(str::to_owned).collect())
        .collect();
    let made = crate::theme_build::side_text(&f.theme, MADE_FROM).unwrap_or_default();
    let mut poses = pose_files(&rules, &made);
    poses.extend(older_copies(&f.theme, &rules, &made, &poses));
    let pose_run = f.src.join("pose-run").join("poses").is_dir();
    let (records, mut problems) = element::read_all(&f.src);
    for r in &records {
        problems.extend(
            element::problems(r)
                .into_iter()
                .map(|p| format!("{}: {p}", r.id)),
        );
    }
    problems.extend(element::problems_across(&records));
    // Each record run, when asked: its pictures by name.
    let mut built: BTreeMap<&str, Built> = BTreeMap::new();
    let mut since = Vec::new();
    let mut scripts: Vec<ScriptToRun> = Vec::new();
    // The proof of each record whose scripts were not run, and how each
    // run of a record's scripts came out.
    let mut proofs: BTreeMap<&str, crate::theme_proof::Proof> = BTreeMap::new();
    let mut script_runs: Vec<(String, bool)> = Vec::new();
    if run.build {
        for r in records
            .iter()
            .filter(|r| run.only.is_none_or(|id| r.id == id))
        {
            let scripted = r.steps.iter().any(|s| matches!(s, Step::Script { .. }));
            match build_record(f, r, run.run_scripts) {
                Build::Skipped(_) => {}
                Build::NotRun(n) => {
                    since.extend(n.since.iter().map(|l| format!("{}: {l}", r.id)));
                    scripts.extend(n.scripts);
                    proofs.insert(&r.id, crate::theme_proof::read(f, r));
                }
                Build::Failed(e) => {
                    problems.push(format!("{}: can't be built: {e}", r.id));
                    if scripted && run.run_scripts {
                        script_runs.push((r.id.clone(), false));
                    }
                }
                Build::Built(b) => {
                    since.extend(b.since.iter().map(|l| format!("{}: {l}", r.id)));
                    if scripted {
                        let equal = r.outputs.iter().all(|o| {
                            let made = b.pictures.get(&o.from);
                            let file = Rgba::load(&output_file(f, &o.file)).ok();
                            matches!((made, file), (Some(m), Some(s))
                                if [m.width, m.height] == [s.width, s.height]
                                    && theme_ops::diff(m, &s).pixels == 0)
                        });
                        script_runs.push((r.id.clone(), equal));
                    }
                    built.insert(&r.id, *b);
                }
            }
        }
    }
    // The first record that names each file.
    let mut by_file: BTreeMap<&str, (&Record, &element::Output)> = BTreeMap::new();
    for r in &records {
        for o in &r.outputs {
            by_file.entry(&o.file).or_insert((r, o));
        }
    }
    let drawn = rules.files();
    let entries = drawn
        .iter()
        .map(|file| {
            let sha256 = fs::read(f.theme.join(file))
                .ok()
                .map(|b| element::sha_of(&b));
            let of = by_file.get(file.as_str());
            let (mut diff, mut sizes, mut stale_now) = (None, None, Vec::new());
            // A pose's picture is the pose's, but in a theme with no pose
            // run, where an adopted record names it.
            let adopted_here = of.is_some_and(|(r, _)| matches!(r.source, Source::Adopted(_)));
            let class = match of {
                _ if poses.contains(file) && (pose_run || !adopted_here) => POSE,
                None => NONE,
                Some((r, o)) => {
                    let same = sha256.as_deref() == Some(o.sha256.as_str());
                    let made = built
                        .get(r.id.as_str())
                        .and_then(|b| b.pictures.get(&o.from).map(|p| (b, p)));
                    match (matches!(r.source, Source::Adopted(_)), same, made) {
                        (true, true, _) => ADOPTED,
                        (true, false, _) => ADOPTED_CHANGED,
                        (false, _, Some((b, pic))) => {
                            let shipped =
                                Rgba::load(&f.theme.join(file)).unwrap_or_else(|_| Rgba::new(0, 0));
                            let d = theme_ops::diff(pic, &shipped);
                            let (a, b_size) =
                                ([pic.width, pic.height], [shipped.width, shipped.height]);
                            if d.pixels == 0 && a == b_size {
                                RECIPE
                            } else {
                                diff = Some(d);
                                sizes = (a != b_size).then_some([a, b_size]);
                                stale_now.clone_from(&b.since);
                                DIFFERS
                            }
                        }
                        (false, true, None) => RECORDED,
                        (false, false, None) => CHANGED,
                    }
                }
            };
            let of = of.filter(|_| class != POSE);
            Entry {
                file: file.clone(),
                class,
                element: of.map(|(r, _)| r.id.clone()),
                recorded: of.map(|(_, o)| o.sha256.clone()),
                sha256,
                diff,
                sizes,
                since: stale_now,
                script_not_run: of.is_some_and(|(r, _)| scripts.iter().any(|s| s.element == r.id)),
                proved: match of.and_then(|(r, _)| proofs.get(r.id.as_str())) {
                    Some(crate::theme_proof::Proof::Holds(w)) => Some(w.clone()),
                    _ => None,
                },
                proof_stale: match of.and_then(|(r, _)| proofs.get(r.id.as_str())) {
                    Some(crate::theme_proof::Proof::Stale(why)) => why.clone(),
                    _ => Vec::new(),
                },
            }
        })
        .collect();
    let used: BTreeSet<&String> = drawn.iter().collect();
    let undrawn = crate::theme_look::files_under(&f.theme)
        .into_iter()
        .filter(|p| crate::theme_look::is_picture(p) && !used.contains(p))
        .collect();
    let mut stale = Vec::new();
    for r in &records {
        for o in &r.outputs {
            if !used.contains(&o.file) {
                stale.push(format!("{}: art.txt draws no {}", r.id, o.file));
                continue;
            }
            for feed in &o.feeds {
                if !fed(&lines, &o.file, feed) {
                    stale.push(format!(
                        "{}: {} feeds `{feed}`, a line art.txt no longer has",
                        r.id, o.file
                    ));
                }
            }
        }
    }
    Ok(Inventory {
        entries,
        undrawn,
        stale,
        problems,
        since,
        scripts,
        script_runs,
        records,
        lines,
        pose_run,
    })
}

pub(crate) fn short(sha: &str) -> &str {
    gp_mcp::pose::sha12(sha)
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What `gp theme element check` says.
fn check_text(inv: &Inventory, entries: &[&Entry], only: Option<&str>, build: bool) -> String {
    let count = |c: &str| entries.iter().filter(|e| e.class == c).count();
    let mut t = format!(
        "{}{}: {}\n",
        plural(entries.len(), "picture", "pictures"),
        match only {
            Some(id) => format!(" of element {id}"),
            None => " art.txt draws".to_owned(),
        },
        classes(build)
            .iter()
            .map(|c| format!("{} {c}", count(c)))
            .collect::<Vec<_>>()
            .join("; ")
    );
    let heads = [
        (RECIPE, "recipe (its record, run again, gives the file)"),
        (
            DIFFERS,
            "differs (its record, run again, gives other pixels)",
        ),
        (
            RECORDED,
            if build {
                "recorded (the record's hash is the file's; its record was not run: it could not be built, or it has a script step, see below)"
            } else {
                "recorded (the record's hash is the file's; no record was run)"
            },
        ),
        (
            CHANGED,
            "changed (a record names it and the file's bytes are others)",
        ),
        (
            ADOPTED,
            "adopted (kept as it ships: gp can't make it again)",
        ),
        (
            ADOPTED_CHANGED,
            "adopted, changed (the file's bytes are not the ones adopted)",
        ),
        (
            NONE,
            "none (no record: gp theme element adopt gives it one)",
        ),
    ];
    // The decision an adopted record keeps, when it keeps one.
    let kept_of = |id: &str| {
        inv.records
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| r.kept.as_ref())
    };
    for (class, head) in heads {
        let of: Vec<&&Entry> = entries.iter().filter(|e| e.class == class).collect();
        if of.is_empty() {
            continue;
        }
        t.push_str(&format!("{head}:\n"));
        for e in of {
            let id = e.element.as_deref().unwrap_or("");
            let rec = short(e.recorded.as_deref().unwrap_or(""));
            t.push_str(&match (class, &e.sha256) {
                (NONE, Some(_)) => format!("  {}\n", e.file),
                (NONE, None) => format!("  {} (the file is not there)\n", e.file),
                (RECORDED, _) if e.script_not_run => format!(
                    "  {}  element {id}: its script was not run ({RUN_SCRIPTS} runs it){}\n",
                    e.file,
                    proof_words(e)
                ),
                (ADOPTED, _) if kept_of(id).is_some() => format!(
                    "  {}  element {id}: kept as shipped by decision, {}\n",
                    e.file,
                    kept_of(id).map(element::Kept::words).unwrap_or_default()
                ),
                (RECORDED | ADOPTED | RECIPE, _) => format!("  {}  element {id}\n", e.file),
                (DIFFERS, now) => {
                    let mut l = format!(
                        "  {}  element {id}: {}{}\n",
                        e.file,
                        e.diff.map(|d| diff_words(&d)).unwrap_or_default(),
                        match (e.sizes, now) {
                            (_, None) => "; the file is not there".to_owned(),
                            (Some([a, b]), _) => format!(
                                "; the rebuild is {}x{}, the file {}x{}",
                                a[0], a[1], b[0], b[1]
                            ),
                            _ => String::new(),
                        }
                    );
                    for w in &e.since {
                        l.push_str(&format!("    {w}\n"));
                    }
                    l
                }
                (_, Some(now)) => format!(
                    "  {}  element {id}: recorded {rec}, the file is {}{}\n",
                    e.file,
                    short(now),
                    if e.script_not_run {
                        format!(
                            "; its script was not run ({RUN_SCRIPTS} runs it){}",
                            proof_words(e)
                        )
                    } else {
                        String::new()
                    }
                ),
                (_, None) => format!(
                    "  {}  element {id}: recorded {rec}, the file is not there\n",
                    e.file
                ),
            });
        }
    }
    let mut list = |head: &str, lines: &[String]| {
        if !lines.is_empty() {
            t.push_str(&format!("{head}:\n"));
            lines.iter().for_each(|l| t.push_str(&format!("  {l}\n")));
        }
    };
    if only.is_none() {
        list("theme files nothing draws", &inv.undrawn);
    }
    let mine = |l: &&String| only.is_none_or(|id| l.starts_with(&format!("{id}: ")));
    let stale: Vec<String> = inv.stale.iter().filter(mine).cloned().collect();
    list("records that feed a line art.txt no longer has", &stale);
    let since: Vec<String> = inv.since.iter().filter(mine).cloned().collect();
    list("changed since the record was built", &since);
    let scripts: Vec<String> = inv
        .scripts
        .iter()
        .map(ScriptToRun::line)
        .filter(|l| mine(&l))
        .collect();
    list(
        &format!(
            "scripts not run (gp theme element check {RUN_SCRIPTS} runs them, each in a folder of its own)"
        ),
        &scripts,
    );
    let problems: Vec<String> = inv.problems.iter().filter(mine).cloned().collect();
    list("records with something wrong", &problems);
    t
}

/// What a picture's line says of its script record's proof: nothing when
/// it has none.
fn proof_words(e: &Entry) -> String {
    match (&e.proved, e.proof_stale.is_empty()) {
        (Some(w), _) => format!("; a run proved it equal {w}, and the proof holds"),
        (None, false) => format!("; its proof is stale: {}", e.proof_stale.join("; ")),
        (None, true) => String::new(),
    }
}

/// The classes a check counts: all of them when records are run.
fn classes(build: bool) -> &'static [&'static str] {
    if build { &CLASSES } else { &HASH_CLASSES }
}

/// A difference in words: `3 pixels differ (7.5%), mean 1.25 a channel`.
#[path = "theme_element_shipped.rs"]
mod shipped;

/// What `check --records` says of the pictures with no record: that
/// each has one, or each that has none and that the check refuses them.
fn unrecorded_words(files: &[&str]) -> String {
    if files.is_empty() {
        return "every picture has a record\n".to_owned();
    }
    let mut t = format!(
        "refused: {} no record (every picture of a theme has one: gp theme element adopt writes one for a picture kept as it ships)\n",
        plural(files.len(), "picture has", "pictures have")
    );
    files.iter().for_each(|f| t.push_str(&format!("  {f}\n")));
    t
}

#[cfg(test)]
mod records_tests {
    /// GitHub issue 178: `check --records` names each picture with no
    /// record and says when every picture has one.
    #[test]
    fn the_pictures_with_no_record_are_named_and_refused() {
        assert_eq!(super::unrecorded_words(&[]), "every picture has a record\n");
        let t = super::unrecorded_words(&["art/cup.png", "art/rug.png"]);
        assert!(t.starts_with("refused: 2 pictures have no record"), "{t}");
        assert!(t.ends_with("  art/cup.png\n  art/rug.png\n"), "{t}");
    }
}

pub(crate) fn diff_words(d: &Diff) -> String {
    format!(
        "{} ({}%), mean {} a channel",
        if d.pixels == 1 {
            "1 pixel differs".to_owned()
        } else {
            format!("{} pixels differ", d.pixels)
        },
        d.percent,
        d.mean
    )
}

/// A record's name for one file: the file's name without its extension,
/// in the letters an id takes; with the folder before it when `taken`
/// holds that.
fn id_for(file: &str, taken: &dyn Fn(&str) -> bool) -> Option<String> {
    let clean = |s: &str| -> String {
        let s: String = s
            .to_ascii_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c) {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        s.trim_start_matches(['-', '_', '.']).to_owned()
    };
    let whole = file.rsplit_once('.').map_or(file, |(a, _)| a);
    let stem = whole.rsplit_once('/').map_or(whole, |(_, b)| b);
    [clean(stem), clean(&whole.replace('/', "-"))]
        .into_iter()
        .find(|id| element::id_ok(id) && !taken(id))
}

/// A file as art.txt names it, from what the person typed: `theme/` in
/// front is taken off.
pub(crate) fn as_art_names(file: &str) -> String {
    let f = file.replace('\\', "/");
    let f = f.strip_prefix("./").unwrap_or(&f);
    f.strip_prefix("theme/").unwrap_or(f).to_owned()
}

struct AdoptArgs<'a> {
    files: &'a [String],
    id: Option<&'a str>,
    why: Option<WhyArg>,
    made_by: Option<&'a str>,
    class: Option<element::Class>,
    note: &'a str,
    all_unrecorded: bool,
    write: bool,
}

/// One adopted record to write: its name, its pictures as art.txt names
/// them, and what the record says of them.
struct Adoption<'a> {
    id: &'a str,
    files: &'a [String],
    /// None: script when `made_by` names a file kept in the source
    /// folder, else lost.
    why: Option<element::Why>,
    made_by: &'a str,
    class: Option<element::Class>,
    note: &'a str,
}

/// A picture adopt may take, as art.txt names it: one art.txt draws that
/// is no pose's and that no record names.
fn adoptable(f: &Folders, inv: &Inventory, raw: &str) -> Result<String> {
    let file = as_art_names(raw);
    let Some(e) = inv.entries.iter().find(|e| e.file == file) else {
        bail!("{file}: art.txt draws no such file, so it is no picture of the theme to adopt");
    };
    match (e.class, &e.element) {
        (POSE, _) => bail!(
            "{file} is a pose's picture: its record is the pose's (gp theme pose show), and it is never adopted"
        ),
        (_, Some(id)) => bail!(
            "{file}: element {id} already names it. Its record is {}",
            element::record_path(&f.src, id).display()
        ),
        _ => {}
    }
    Ok(file)
}

/// A name adopt may give a new record: an id's letters, and no record of
/// that name there.
fn id_free(f: &Folders, id: &str) -> Result<()> {
    if !element::id_ok(id) {
        bail!("{id:?} can't name an element: lower-case letters, digits, `-`, `_` and `.`");
    }
    if element::record_path(&f.src, id).exists() {
        bail!(
            "element {id} has a record, {}: adopt writes a new record and changes none",
            element::record_path(&f.src, id).display()
        );
    }
    Ok(())
}

/// The adopted record of `a`: each file's sha256 and size as the theme
/// ships it and the art.txt lines it feeds. Nothing is written.
fn adopted_record(f: &Folders, inv: &Inventory, a: &Adoption) -> Result<Record> {
    // What made it: a script kept in the source folder gives its hash.
    let made_by = a.made_by.trim().to_owned();
    let script = Some(made_by.as_str())
        .filter(|m| !m.is_empty() && !m.starts_with('/') && !m.split('/').any(|p| p == ".."))
        .map(|m| f.src.join(m))
        .filter(|p| p.is_file());
    let script_sha256 = match &script {
        Some(p) => element::sha_of(&fs::read(p).with_context(|| p.display().to_string())?),
        None => String::new(),
    };
    let why = a.why.unwrap_or(if script.is_some() {
        element::Why::Script
    } else {
        element::Why::Lost
    });
    let output = |file: &String| -> Result<element::Output> {
        let p = f.theme.join(file);
        let bytes = fs::read(&p).with_context(|| format!("{}", p.display()))?;
        let img = gp_theme::pix::Rgba::load(&p)
            .map_err(|e| anyhow!("{file}: can't be read as a PNG for its size ({e})"))?;
        Ok(element::Output {
            file: file.clone(),
            from: element::SHIPPED.to_owned(),
            size: [img.width, img.height],
            sha256: element::sha_of(&bytes),
            feeds: feeds_of(&inv.lines, file),
        })
    };
    let r = Record {
        id: a.id.to_owned(),
        scene: String::new(),
        note: a.note.trim().to_owned(),
        class: a.class,
        source: Source::Adopted(element::Adopted {
            why,
            made_by,
            script_sha256,
            near: None,
        }),
        steps: Vec::new(),
        outputs: a.files.iter().map(output).collect::<Result<_>>()?,
        fit: None,
        approved: None,
        shown_with: Vec::new(),
        kept: None,
        turned_down: Vec::new(),
    };
    let wrong = element::problems(&r);
    if !wrong.is_empty() {
        bail!("{}: {}", r.id, wrong.join("; "));
    }
    Ok(r)
}

/// An adopted record's why, as its file writes it.
fn why_of(r: &Record) -> &'static str {
    match &r.source {
        Source::Adopted(a) => a.why.word(),
        _ => "",
    }
}

fn adopt(f: &Folders, a: &AdoptArgs) -> Result<Outcome> {
    if a.files.is_empty() && !a.all_unrecorded {
        bail!("name the pictures to adopt (as art.txt names them), or give --all-unrecorded");
    }
    let inv = inventory(f, BY_HASH)?;
    let mut files: Vec<String> = Vec::new();
    for raw in a.files {
        let file = adoptable(f, &inv, raw)?;
        if !files.contains(&file) {
            files.push(file);
        }
    }
    if a.all_unrecorded {
        for e in inv.entries.iter().filter(|e| e.class == NONE) {
            if !files.contains(&e.file) {
                files.push(e.file.clone());
            }
        }
    }
    if files.is_empty() {
        return Ok(Outcome::ok(
            json!({"src": f.src, "records": [], "written": false}),
            "nothing to adopt: every picture art.txt draws is a pose's or has a record\n"
                .to_owned(),
        ));
    }
    let exists = |id: &str| element::record_path(&f.src, id).exists();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    match a.id {
        Some(id) => {
            id_free(f, id)?;
            groups.push((id.to_owned(), files));
        }
        None => {
            for file in files {
                let taken = |id: &str| exists(id) || groups.iter().any(|(g, _)| g == id);
                let id = id_for(&file, &taken).ok_or_else(|| {
                    anyhow!("{file}: no free name for its record from the file's name; give --id")
                })?;
                groups.push((id, vec![file]));
            }
        }
    }
    let mut records = Vec::new();
    for (id, files) in &groups {
        records.push(adopted_record(
            f,
            &inv,
            &Adoption {
                id,
                files,
                why: a.why.map(WhyArg::why),
                made_by: a.made_by.unwrap_or(""),
                class: a.class,
                note: a.note,
            },
        )?);
    }
    let mut text = String::new();
    for r in &records {
        let path = element::record_path(&f.src, &r.id);
        if a.write {
            element::write(&f.src, r).map_err(|e| anyhow!("{e}"))?;
        }
        text.push_str(&format!(
            "{} {}: adopted ({}), {}\n",
            if a.write { "wrote" } else { "would write" },
            path.display(),
            why_of(r),
            r.outputs
                .iter()
                .map(|o| format!(
                    "{} {}x{} {}",
                    o.file,
                    o.size[0],
                    o.size[1],
                    short(&o.sha256)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let n = plural(records.len(), "record", "records");
    text.push_str(&if a.write {
        format!("{n} written\n")
    } else {
        format!("{n} would be written; nothing was written: give --write\n")
    });
    Ok(Outcome::ok(
        json!({"src": f.src, "records": records, "written": a.write}),
        text,
    ))
}

/// The keys of a plan's group that adopt reads.
const PLAN_KEYS: [&str; 6] = ["id", "files", "why", "made_by", "class", "note"];

/// One group of a plan as its JSON says it.
struct PlanGroup {
    id: String,
    files: Vec<String>,
    why: element::Why,
    made_by: String,
    class: Option<element::Class>,
    note: String,
}

/// Reads one group of a plan. `Err` holds every fault of its fields.
fn plan_group(g: &serde_json::Map<String, serde_json::Value>) -> Result<PlanGroup, Vec<String>> {
    use serde_json::Value;
    let mut wrong: Vec<String> = Vec::new();
    // A key that holds words: None when it is not there (or null).
    let mut words = |key: &str, needed: bool| -> Option<String> {
        match g.get(key) {
            Some(Value::String(s)) if !(needed && s.trim().is_empty()) => Some(s.clone()),
            None | Some(Value::Null) if !needed => None,
            None | Some(Value::Null) => {
                wrong.push(format!("it has no `{key}`"));
                None
            }
            Some(v) => {
                wrong.push(format!("its `{key}` is {v}, not words"));
                None
            }
        }
    };
    let id = words("id", true);
    let why = words("why", true);
    let made_by = words("made_by", false).unwrap_or_default();
    let class = words("class", false);
    let note = words("note", false).unwrap_or_default();
    let why = why.and_then(|w| match w.as_str() {
        "hand" => Some(element::Why::Hand),
        "script" => Some(element::Why::Script),
        "lost" => Some(element::Why::Lost),
        _ => {
            wrong.push(format!(
                "its `why` is {w:?}: one of `hand`, `script`, `lost`"
            ));
            None
        }
    });
    let class = match class.as_deref() {
        None => None,
        Some("item") => Some(element::Class::Item),
        Some("block") => Some(element::Class::Block),
        Some(c) => {
            wrong.push(format!("its `class` is {c:?}: `item` or `block`"));
            None
        }
    };
    let mut files: Vec<String> = Vec::new();
    match g.get("files") {
        Some(Value::Array(a)) if !a.is_empty() => {
            for v in a {
                match v.as_str() {
                    Some(s) => files.push(s.to_owned()),
                    None => wrong.push(format!("its `files` holds {v}, not a file's name")),
                }
            }
        }
        Some(Value::Array(_)) => wrong.push("its `files` is empty".to_owned()),
        None => wrong.push("it has no `files`".to_owned()),
        Some(v) => wrong.push(format!("its `files` is {v}, not a list of files")),
    }
    match (id, why) {
        (Some(id), Some(why)) if wrong.is_empty() => Ok(PlanGroup {
            id,
            files,
            why,
            made_by,
            class,
            note,
        }),
        _ => Err(wrong),
    }
}

/// `gp theme element adopt GAME THEME --plan FILE`: one adopted record
/// for each group of the plan, every group checked before any is written.
fn adopt_plan(f: &Folders, plan: &std::path::Path, write: bool) -> Result<Outcome> {
    let text = fs::read_to_string(plan).with_context(|| format!("{}", plan.display()))?;
    let whole: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| anyhow!("{}: not JSON ({e})", plan.display()))?;
    let Some(groups) = whole
        .as_array()
        .or_else(|| whole.get("groups").and_then(|g| g.as_array()))
    else {
        bail!(
            "{}: a plan is a list of groups, or an object with a `groups` list",
            plan.display()
        );
    };
    if groups.is_empty() {
        bail!("{}: the plan has no group", plan.display());
    }
    let inv = inventory(f, BY_HASH)?;
    let mut ignored: BTreeSet<String> = BTreeSet::new();
    let mut records: Vec<Record> = Vec::new();
    // Each refusal: the group's number from 1, its id or empty, and why.
    let mut refused: Vec<(usize, String, String)> = Vec::new();
    // The ids and the files of the groups before, with the group's number.
    let mut ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    for (n, g) in groups.iter().enumerate() {
        let n = n + 1;
        let said = g
            .get("id")
            .and_then(|i| i.as_str())
            .unwrap_or("")
            .to_owned();
        let Some(map) = g.as_object() else {
            refused.push((n, said, format!("it is {g}, not a group")));
            continue;
        };
        ignored.extend(
            map.keys()
                .filter(|k| !PLAN_KEYS.contains(&k.as_str()))
                .cloned(),
        );
        let pg = match plan_group(map) {
            Ok(pg) => pg,
            Err(wrong) => {
                refused.extend(wrong.into_iter().map(|w| (n, said.clone(), w)));
                continue;
            }
        };
        let mut wrong: Vec<String> = Vec::new();
        if let Some(first) = ids.get(&pg.id) {
            wrong.push(format!("the id {} is group {first}'s too", pg.id));
        } else if let Err(e) = id_free(f, &pg.id) {
            wrong.push(e.to_string());
        }
        ids.entry(pg.id.clone()).or_insert(n);
        let mut files: Vec<String> = Vec::new();
        for raw in &pg.files {
            match adoptable(f, &inv, raw) {
                Ok(file) => {
                    match taken.get(&file) {
                        Some(first) if *first != n => {
                            wrong.push(format!("{file} is in group {first} too"));
                        }
                        _ => {}
                    }
                    taken.entry(file.clone()).or_insert(n);
                    if !files.contains(&file) {
                        files.push(file);
                    }
                }
                Err(e) => wrong.push(e.to_string()),
            }
        }
        if wrong.is_empty() {
            match adopted_record(
                f,
                &inv,
                &Adoption {
                    id: &pg.id,
                    files: &files,
                    why: Some(pg.why),
                    made_by: &pg.made_by,
                    class: pg.class,
                    note: &pg.note,
                },
            ) {
                Ok(r) => records.push(r),
                Err(e) => wrong.push(e.to_string()),
            }
        }
        refused.extend(wrong.into_iter().map(|w| (n, pg.id.clone(), w)));
    }
    let ignored: Vec<String> = ignored.into_iter().collect();
    let ignored_line = if ignored.is_empty() {
        String::new()
    } else {
        format!(
            "ignored keys of the plan's groups: {}\n",
            ignored.join(", ")
        )
    };
    if !refused.is_empty() {
        let bad: BTreeSet<usize> = refused.iter().map(|r| r.0).collect();
        let mut t = format!(
            "{} of {} refused; nothing was written:\n",
            bad.len(),
            plural(groups.len(), "group", "groups")
        );
        for (n, id, why) in &refused {
            if id.is_empty() {
                t.push_str(&format!("  group {n}: {why}\n"));
            } else {
                t.push_str(&format!("  group {n} ({id}): {why}\n"));
            }
        }
        t.push_str(&ignored_line);
        let mut o = Outcome::ok(
            json!({
                "src": f.src,
                "plan": plan,
                "groups": groups.len(),
                "records": [],
                "refused": refused
                    .iter()
                    .map(|(n, id, why)| json!({"group": n, "id": id, "why": why}))
                    .collect::<Vec<_>>(),
                "ignored_keys": ignored,
                "written": false,
            }),
            t,
        );
        o.exit = 1;
        return Ok(o);
    }
    let mut t = String::new();
    for r in &records {
        if write {
            element::write(&f.src, r).map_err(|e| anyhow!("{e}"))?;
        }
        t.push_str(&format!(
            "{} {}: {}, adopted ({}), class {}\n",
            if write { "wrote" } else { "would write" },
            r.id,
            plural(r.outputs.len(), "picture", "pictures"),
            why_of(r),
            r.class.map_or("none", element::Class::word),
        ));
    }
    let pictures: usize = records.iter().map(|r| r.outputs.len()).sum();
    let n = format!(
        "{} of {}",
        plural(records.len(), "record", "records"),
        plural(pictures, "picture", "pictures")
    );
    t.push_str(&if write {
        format!("{n} written\n")
    } else {
        format!("{n} would be written; nothing was written: give --write\n")
    });
    t.push_str(&ignored_line);
    Ok(Outcome::ok(
        json!({
            "src": f.src,
            "plan": plan,
            "groups": groups.len(),
            "records": records,
            "refused": [],
            "ignored_keys": ignored,
            "written": write,
        }),
        t,
    ))
}

/// The keys of a plan's group that keep reads.
const KEEP_KEYS: [&str; 4] = ["id", "why", "by", "at"];

/// Who decided, when `--by` and a plan's group name no one.
const KEEP_BY: &str = "owner";

/// Today's date, UTC, as a record's `kept.at` writes a day.
fn today() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    crate::theme_catalogue::when(ms)[..10].to_owned()
}

/// What `gp theme element keep` was given.
struct KeepArgs<'a> {
    ids: &'a [String],
    why: Option<&'a str>,
    by: Option<&'a str>,
    at: Option<&'a str>,
    plan: Option<&'a std::path::Path>,
    write: bool,
}

/// One element to keep as shipped, as the arguments or a plan's group
/// say it: its place from 1, its id, and the decision.
struct Keeping {
    n: usize,
    id: String,
    kept: element::Kept,
}

/// `gp theme element keep`: the decision that adopted records' pictures
/// are kept as shipped, written as a `[kept]` table at the end of each
/// record ([`element::keep_text`]), every element checked before any
/// file is written.
fn keep(f: &Folders, a: &KeepArgs) -> Result<Outcome> {
    use serde_json::Value;
    let day = a.at.map_or_else(today, |d| d.trim().to_owned());
    let by = |own: Option<&str>| a.by.or(own).unwrap_or(KEEP_BY).trim().to_owned();
    // Each refusal: the element's place from 1, its id or empty, and why.
    let mut refused: Vec<(usize, String, String)> = Vec::new();
    let mut wanted: Vec<Keeping> = Vec::new();
    let mut ignored: BTreeSet<String> = BTreeSet::new();
    let count;
    match a.plan {
        None => {
            if a.ids.is_empty() {
                bail!(
                    "name the elements to keep as shipped, by their records' names, or give --plan FILE"
                );
            }
            let Some(why) = a.why else {
                bail!("say why it is kept as shipped: --why TEXT");
            };
            count = a.ids.len();
            for (n, id) in a.ids.iter().enumerate() {
                wanted.push(Keeping {
                    n: n + 1,
                    id: id.clone(),
                    kept: element::Kept {
                        by: by(None),
                        at: day.clone(),
                        why: why.trim().to_owned(),
                    },
                });
            }
        }
        Some(plan) => {
            let text = fs::read_to_string(plan).with_context(|| format!("{}", plan.display()))?;
            let whole: Value = serde_json::from_str(&text)
                .map_err(|e| anyhow!("{}: not JSON ({e})", plan.display()))?;
            let Some(groups) = whole
                .as_array()
                .or_else(|| whole.get("groups").and_then(|g| g.as_array()))
            else {
                bail!(
                    "{}: a plan is a list of groups, or an object with a `groups` list",
                    plan.display()
                );
            };
            if groups.is_empty() {
                bail!("{}: the plan has no group", plan.display());
            }
            count = groups.len();
            for (n, g) in groups.iter().enumerate() {
                let n = n + 1;
                let said = g.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                let Some(map) = g.as_object() else {
                    refused.push((n, said, format!("it is {g}, not a group")));
                    continue;
                };
                ignored.extend(
                    map.keys()
                        .filter(|k| !KEEP_KEYS.contains(&k.as_str()))
                        .cloned(),
                );
                let mut wrong: Vec<String> = Vec::new();
                // A key that holds words: None when it is not there.
                let mut words = |key: &str| -> Option<String> {
                    match map.get(key) {
                        Some(Value::String(s)) => Some(s.clone()),
                        None | Some(Value::Null) => None,
                        Some(v) => {
                            wrong.push(format!("its `{key}` is {v}, not words"));
                            None
                        }
                    }
                };
                let (id, own_why, own_by, own_at) =
                    (words("id"), words("why"), words("by"), words("at"));
                if id.as_deref().is_none_or(|i| i.trim().is_empty()) && wrong.is_empty() {
                    wrong.push("it has no `id`".to_owned());
                }
                let why = match (a.why, own_why.as_deref().map(str::trim)) {
                    (Some(w), _) => w.trim().to_owned(),
                    (None, Some(w @ ("hand" | "script" | "lost"))) => {
                        wrong.push(format!(
                            "its `why` is {w:?}, an adopt plan's word for what made the picture: say why it is kept as shipped, in the group or with --why TEXT for every group"
                        ));
                        String::new()
                    }
                    (None, Some(w)) if !w.is_empty() => w.to_owned(),
                    (None, _) => {
                        // A `why` that is not words is said already.
                        if wrong.is_empty() {
                            wrong.push(
                                "it has no `why`, and no --why TEXT says why for every group"
                                    .to_owned(),
                            );
                        }
                        String::new()
                    }
                };
                if !wrong.is_empty() {
                    refused.extend(wrong.into_iter().map(|w| (n, said.clone(), w)));
                    continue;
                }
                wanted.push(Keeping {
                    n,
                    id: id.unwrap_or_default().trim().to_owned(),
                    kept: element::Kept {
                        by: by(own_by.as_deref()),
                        at: a
                            .at
                            .map_or(own_at.unwrap_or_else(|| day.clone()), |_| day.clone())
                            .trim()
                            .to_owned(),
                        why,
                    },
                });
            }
        }
    }
    // Each record's file as it will be, checked: nothing is written yet.
    let mut texts: Vec<(PathBuf, String, Record)> = Vec::new();
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    for k in &wanted {
        let mut no = |why: String| refused.push((k.n, k.id.clone(), why));
        if let Some(n) = first.get(k.id.as_str()) {
            no(format!(
                "the id {} is given twice: it is {}'s too",
                k.id,
                if a.plan.is_some() {
                    format!("group {n}")
                } else {
                    format!("argument {n}")
                }
            ));
            continue;
        }
        first.insert(&k.id, k.n);
        let path = element::record_path(&f.src, &k.id);
        if !element::id_ok(&k.id) || !path.is_file() {
            no(format!(
                "element {} has no record ({} is not there): only an adopted record is kept as shipped, and gp theme element adopt writes one",
                k.id,
                path.display()
            ));
            continue;
        }
        let r = match element::read(&f.src, &k.id) {
            Ok(r) => r,
            Err(e) => {
                no(e);
                continue;
            }
        };
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                no(format!("{}: {e}", path.display()));
                continue;
            }
        };
        let new = match element::keep_text(&text, &k.kept) {
            Ok(t) => t,
            Err(e) => {
                no(format!("{e} (its record is {})", path.display()));
                continue;
            }
        };
        // The decision is for the pictures as the record names them.
        let mut changed = false;
        for o in &r.outputs {
            let now = fs::read(f.theme.join(&o.file))
                .ok()
                .map(|b| element::sha_of(&b));
            if now.as_deref() != Some(o.sha256.as_str()) {
                changed = true;
                no(format!(
                    "{} is not the picture its record names (recorded {}, the file is {}): it is adopted and changed, and a changed picture is not kept. Put the file back, or adopt it again as it is now",
                    o.file,
                    short(&o.sha256),
                    now.as_deref().map_or("not there", short)
                ));
            }
        }
        if !changed {
            texts.push((path, new, r));
        }
    }
    let ignored: Vec<String> = ignored.into_iter().collect();
    let ignored_line = if ignored.is_empty() {
        String::new()
    } else {
        format!(
            "ignored keys of the plan's groups: {}\n",
            ignored.join(", ")
        )
    };
    let (one, many) = if a.plan.is_some() {
        ("group", "groups")
    } else {
        ("element", "elements")
    };
    if !refused.is_empty() {
        // In the order the elements were given.
        refused.sort_by_key(|r| r.0);
        let bad: BTreeSet<usize> = refused.iter().map(|r| r.0).collect();
        let mut t = format!(
            "{} of {} refused; nothing was written:\n",
            bad.len(),
            plural(count, one, many)
        );
        for (n, id, why) in &refused {
            t.push_str(&match (a.plan.is_some(), id.is_empty()) {
                (true, true) => format!("  group {n}: {why}\n"),
                (true, false) => format!("  group {n} ({id}): {why}\n"),
                (false, _) => format!("  {id}: {why}\n"),
            });
        }
        t.push_str(&ignored_line);
        let mut o = Outcome::ok(
            json!({
                "src": f.src,
                "plan": a.plan,
                "records": [],
                "refused": refused
                    .iter()
                    .map(|(n, id, why)| json!({"n": n, "id": id, "why": why}))
                    .collect::<Vec<_>>(),
                "ignored_keys": ignored,
                "written": false,
            }),
            t,
        );
        o.exit = 1;
        return Ok(o);
    }
    let mut t = String::new();
    let mut listed = Vec::new();
    for ((path, new, r), k) in texts.iter().zip(&wanted) {
        if a.write {
            fs::write(path, new).with_context(|| format!("writing {}", path.display()))?;
        }
        t.push_str(&format!(
            "{} {}: {} kept as shipped, {}\n",
            if a.write { "marked" } else { "would mark" },
            r.id,
            plural(r.outputs.len(), "picture", "pictures"),
            k.kept.words()
        ));
        listed.push(json!({
            "id": r.id,
            "record": path,
            "files": r.outputs.iter().map(|o| &o.file).collect::<Vec<_>>(),
            "kept": k.kept,
        }));
    }
    let pictures: usize = texts.iter().map(|(_, _, r)| r.outputs.len()).sum();
    let n = format!(
        "{} of {}",
        plural(texts.len(), "record", "records"),
        plural(pictures, "picture", "pictures")
    );
    t.push_str(&if a.write {
        format!("{n} marked kept as shipped by decision: the [kept] table was added to each record, and nothing else was written\n")
    } else {
        format!("{n} would be marked kept as shipped by decision; nothing was written: give --write\n")
    });
    t.push_str(&ignored_line);
    Ok(Outcome::ok(
        json!({
            "src": f.src,
            "plan": a.plan,
            "records": listed,
            "refused": [],
            "ignored_keys": ignored,
            "written": a.write,
        }),
        t,
    ))
}

/// The elements a record takes a picture from (`element:ID#FILE`), in its
/// source's inputs and its script steps'.
pub(crate) fn takes_from(r: &Record) -> Vec<&str> {
    fn of(from: &str) -> Option<&str> {
        from.strip_prefix("element:")
            .map(|rest| rest.split_once('#').map_or(rest, |(id, _)| id))
    }
    let mut out: Vec<&str> = Vec::new();
    if let Source::Derived(d) = &r.source {
        out.extend(d.inputs.iter().filter_map(|i| of(&i.from)));
    }
    for s in &r.steps {
        if let Step::Script { inputs, .. } = s {
            out.extend(inputs.iter().filter_map(|i| of(&i.from)));
        }
    }
    out
}

/// `chosen` in an order that builds an element after each chosen element
/// it takes a picture from; by id otherwise, and where they go round.
fn build_order<'a>(chosen: &[&'a Record]) -> Vec<&'a Record> {
    fn visit<'a>(
        r: &'a Record,
        chosen: &[&'a Record],
        seen: &mut BTreeSet<&'a str>,
        out: &mut Vec<&'a Record>,
    ) {
        if !seen.insert(&r.id) {
            return;
        }
        for dep in takes_from(r) {
            if let Some(d) = chosen.iter().find(|c| c.id == dep) {
                visit(d, chosen, seen, out);
            }
        }
        out.push(r);
    }
    let (mut seen, mut out) = (BTreeSet::new(), Vec::new());
    for r in chosen {
        visit(r, chosen, &mut seen, &mut out);
    }
    out
}

/// `gp theme element build`: each record run, and each output held
/// against the theme's file; with `write`, the files and the records
/// written.
fn build(f: &Folders, ids: &[String], write: bool, run_scripts: bool) -> Result<Outcome> {
    let (records, unread) = element::read_all(&f.src);
    let mut chosen: Vec<&Record> = Vec::new();
    for id in ids {
        match records.iter().find(|r| &r.id == id) {
            Some(r) if !chosen.iter().any(|c| c.id == r.id) => chosen.push(r),
            Some(_) => {}
            None => bail!(
                "no element {id}: {} is not there, or can't be read",
                element::record_path(&f.src, id).display()
            ),
        }
    }
    if ids.is_empty() {
        chosen = records.iter().collect();
    }
    let art_path = f.theme.join("art.txt");
    let (mut text, mut list) = (String::new(), Vec::new());
    let (mut equal, mut differ, mut skipped, mut failed) = (0usize, 0usize, 0usize, 0usize);
    if ids.is_empty() {
        for u in &unread {
            failed += 1;
            text.push_str(&format!("can't be read: {u}\n"));
        }
    }
    let mut scripts: Vec<ScriptToRun> = Vec::new();
    let used = used_files(f);
    for r in build_order(&chosen) {
        let b = match build_record(f, r, run_scripts) {
            Build::NotRun(n) => {
                skipped += 1;
                let why =
                    format!("it has a script step, and a script is run only with {RUN_SCRIPTS}");
                text.push_str(&format!("{}: skipped ({why})\n", r.id));
                for s in &n.scripts {
                    text.push_str(&format!("    {}\n", s.line()));
                }
                for l in &n.since {
                    text.push_str(&format!("    {l}\n"));
                }
                list.push(json!({
                    "id": r.id,
                    "state": "skipped",
                    "why": why,
                    "script_not_run": true,
                    "changed_since_build": n.since,
                }));
                scripts.extend(n.scripts);
                continue;
            }
            Build::Skipped(why) => {
                skipped += 1;
                text.push_str(&format!("{}: skipped ({why})\n", r.id));
                list.push(json!({"id": r.id, "state": "skipped", "why": why}));
                continue;
            }
            Build::Failed(why) => {
                failed += 1;
                text.push_str(&format!("{}: not built: {why}\n", r.id));
                list.push(json!({"id": r.id, "state": "failed", "why": why}));
                continue;
            }
            Build::Built(b) => b,
        };
        if let Some(o) = r.outputs.iter().find(|o| !o.file.ends_with(".png")) {
            failed += 1;
            let why = format!("output {} is not a PNG, and a build writes PNGs", o.file);
            text.push_str(&format!("{}: not built: {why}\n", r.id));
            list.push(json!({"id": r.id, "state": "failed", "why": why}));
            continue;
        }
        let mut new = r.clone();
        let mut outs = Vec::new();
        for (o, new_o) in r.outputs.iter().zip(&mut new.outputs) {
            let pic = &b.pictures[&o.from];
            let in_theme = ships(o, &used);
            let path = output_dest(f, &o.file, in_theme);
            let shipped = Rgba::load(&path).ok();
            let d = theme_ops::diff(pic, shipped.as_ref().unwrap_or(&Rgba::new(0, 0)));
            let size = [pic.width, pic.height];
            let same = shipped.is_some() && d.pixels == 0;
            let mut line = if same {
                equal += 1;
                format!("{}: {} equal", r.id, o.file)
            } else {
                differ += 1;
                format!(
                    "{}: {} differs: {}{}",
                    r.id,
                    o.file,
                    diff_words(&d),
                    match &shipped {
                        None => "; the file is not there".to_owned(),
                        Some(s) if [s.width, s.height] != size => format!(
                            "; the rebuild is {}x{}, the file {}x{}",
                            size[0], size[1], s.width, s.height
                        ),
                        Some(_) => String::new(),
                    }
                )
            };
            // The file's hash for the record: the file's own bytes where
            // the pixels are the same, so an equal file is never written
            // again; else the rebuild's PNG.
            let png = (!same).then(|| pic.png());
            let sha256 = match &png {
                Some(bytes) => element::sha_of(bytes),
                None => element::sha_of(&fs::read(&path).with_context(|| o.file.clone())?),
            };
            if let (true, Some(bytes)) = (write, &png) {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
                }
                fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
                line.push_str(&format!(
                    "; wrote it, {}x{} {}",
                    size[0],
                    size[1],
                    short(&sha256)
                ));
            }
            if !in_theme {
                line.push_str(&format!(
                    "; {} under the source ({}), not in the theme folder: it feeds no line of art.txt, and nothing draws or reads it",
                    if write && png.is_some() { "kept" } else { "its file is" },
                    path.display()
                ));
            }
            // A stage piece's line keeps its piece's size: one that had
            // the output's recorded size follows it to the new one.
            if size != o.size
                && let Ok(art) = fs::read_to_string(&art_path)
            {
                for feed in &o.feeds {
                    let Some(name) = feed.strip_prefix("stage_piece ") else {
                        continue;
                    };
                    let had = art.lines().find_map(|l| {
                        let w: Vec<&str> = l.split_whitespace().collect();
                        (w.len() >= 5
                            && w[0] == "stage_piece"
                            && w[1] == name
                            && w[2] == o.file
                            && w[3] == o.size[0].to_string()
                            && w[4] == o.size[1].to_string())
                        .then(|| w.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>())
                    });
                    let Some(mut w) = had else { continue };
                    w[3] = size[0].to_string();
                    w[4] = size[1].to_string();
                    let piece = w.join(" ");
                    if write {
                        let set = crate::theme_look_cut::set_piece_line(&art, name, &piece);
                        ArtRules::read(&set)
                            .map_err(|e| anyhow!("{} with `{piece}`: {e}", art_path.display()))?;
                        fs::write(&art_path, set)
                            .with_context(|| format!("writing {}", art_path.display()))?;
                        line.push_str(&format!("; `{piece}` in art.txt"));
                    } else {
                        line.push_str(&format!("; art.txt's line would be `{piece}`"));
                    }
                }
            }
            new_o.sha256.clone_from(&sha256);
            new_o.size = size;
            text.push_str(&line);
            text.push('\n');
            outs.push(json!({
                "file": o.file,
                "equal": same,
                "diff": (!same).then_some(d),
                "size": size,
                "sha256": sha256,
                "wrote": write && !same,
                "unshipped": !in_theme,
            }));
        }
        for l in &b.since {
            text.push_str(&format!("    {l}\n"));
        }
        // The inputs' and scripts' hashes as this build read them.
        if let Source::Derived(d) = &mut new.source {
            for (i, sha) in d.inputs.iter_mut().zip(&b.inputs_now) {
                i.sha256.clone_from(sha);
            }
        }
        for (at, (script, ins)) in &b.scripts_now {
            if let Some(Step::Script {
                script_sha256,
                inputs,
                ..
            }) = new.steps.get_mut(*at)
            {
                script_sha256.clone_from(script);
                for (i, sha) in inputs.iter_mut().zip(ins) {
                    if let Some(sha) = sha {
                        i.sha256.clone_from(sha);
                    }
                }
            }
        }
        let record_changed = new != *r;
        if write && record_changed {
            let p = element::write(&f.src, &new).map_err(|e| anyhow!("{e}"))?;
            text.push_str(&format!("{}: record written, {}\n", r.id, p.display()));
        }
        list.push(json!({
            "id": r.id,
            "state": "built",
            "outputs": outs,
            "changed_since_build": b.since,
            "record_written": write && record_changed,
        }));
    }
    let mut sum = format!(
        "{} equal, {}",
        plural(equal, "output", "outputs"),
        if differ == 1 {
            "1 differs".to_owned()
        } else {
            format!("{differ} differ")
        }
    );
    if skipped > 0 {
        sum.push_str(&format!(
            "; {} skipped",
            plural(skipped, "record", "records")
        ));
    }
    if failed > 0 {
        sum.push_str(&format!(
            "; {} not built",
            plural(failed, "record", "records")
        ));
    }
    text.push_str(&if write {
        format!("{sum}; written\n")
    } else {
        format!("{sum}; nothing was written: give --write\n")
    });
    let mut o = Outcome::ok(
        json!({
            "theme": f.theme,
            "src": f.src,
            "elements": list,
            "unread": if ids.is_empty() { unread } else { Vec::new() },
            "equal": equal,
            "differ": differ,
            "written": write,
            "scripts_run": run_scripts,
            "scripts": scripts,
        }),
        text,
    );
    o.exit = u8::from(failed > 0);
    Ok(o)
}

/// `gp theme element new`: a record of one kind for a person to fill in.
/// One `--shown-with PICTURE@DX,DY` as the record's table.
fn shown_with_arg(arg: &str) -> Result<element::ShownWith> {
    let bad = || {
        anyhow!(
            "--shown-with {arg:?} is not PICTURE@DX,DY, such as pieces/handle.png@-42,15: a picture of the theme and where its top left is from the output's"
        )
    };
    let (picture, at) = arg.rsplit_once('@').ok_or_else(bad)?;
    let (x, y) = at.split_once(',').ok_or_else(bad)?;
    Ok(element::ShownWith {
        output: String::new(),
        picture: as_art_names(picture),
        at: [
            x.trim().parse().map_err(|_| bad())?,
            y.trim().parse().map_err(|_| bad())?,
        ],
        over: true,
        flip: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn new(
    f: &Folders,
    id: &str,
    kind: KindArg,
    out: &[String],
    like: Option<&str>,
    outline: bool,
    shown_with: &[String],
    write: bool,
) -> Result<Outcome> {
    if like.is_some() && kind != KindArg::Prompt {
        bail!("--like is for --kind prompt: the picture a new object has to land like");
    }
    if outline && like.is_none() {
        bail!(
            "--outline goes with --like FILE: the picture whose silhouette the record sends as @outline"
        );
    }
    let like = like.map(as_art_names);
    if !element::id_ok(id) {
        bail!("{id:?} can't name an element: lower-case letters, digits, `-`, `_` and `.`");
    }
    let path = element::record_path(&f.src, id);
    if path.exists() {
        bail!(
            "element {id} has a record, {}: new writes a new record and changes none",
            path.display()
        );
    }
    let lines: Vec<Vec<String>> = fs::read_to_string(f.theme.join("art.txt"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split_whitespace().map(str::to_owned).collect())
        .collect();
    let files: Vec<String> = if out.is_empty() {
        vec![like.clone().unwrap_or_else(|| format!("art/{id}.png"))]
    } else {
        out.iter().map(|o| as_art_names(o)).collect()
    };
    let mut size = [1, 1];
    let mut like_box = None;
    let (source, steps, from) = match kind {
        KindArg::Prompt => {
            let s = crate::theme_element_item::skeleton(f, like.as_deref(), outline)?;
            size = s.size;
            like_box = s.like_box;
            (s.source, s.steps, crate::theme_element_item::PLACED)
        }
        KindArg::Drawn => (
            Source::Drawn(element::Drawn {
                canvas: [16, 16],
                draw: vec![element::Shape::Fill {
                    color: "808080".to_owned(),
                }],
            }),
            Vec::new(),
            element::SOURCE,
        ),
        KindArg::Derived => (
            Source::Derived(element::Derived {
                inputs: vec![element::Input {
                    name: "base".to_owned(),
                    sha256: element::UNKNOWN.to_owned(),
                    from: "theme:art/BASE.png".to_owned(),
                }],
            }),
            vec![Step::Flip {
                on: "base".to_owned(),
                name: "made".to_owned(),
                across: element::Across::X,
            }],
            "made",
        ),
        KindArg::Script => (
            Source::Derived(element::Derived { inputs: Vec::new() }),
            vec![Step::Script {
                run: vec!["python3".to_owned(), format!("scripts/{id}.py")],
                script_sha256: element::UNKNOWN.to_owned(),
                timeout_s: None,
                env: BTreeMap::new(),
                inputs: Vec::new(),
                outputs: vec![element::ScriptOutput {
                    name: "made".to_owned(),
                    file: "made.png".to_owned(),
                }],
            }],
            "made",
        ),
    };
    let r = Record {
        id: id.to_owned(),
        scene: String::new(),
        note: String::new(),
        // An object made on a model is an item, and its record says so.
        class: (kind == KindArg::Prompt).then_some(element::Class::Item),
        source,
        steps,
        outputs: files
            .iter()
            .map(|file| element::Output {
                file: file.clone(),
                from: from.to_owned(),
                size,
                sha256: "0".repeat(64),
                feeds: feeds_of(&lines, file),
            })
            .collect(),
        fit: None,
        approved: None,
        shown_with: shown_with
            .iter()
            .map(|a| shown_with_arg(a))
            .collect::<Result<_>>()?,
        kept: None,
        turned_down: Vec::new(),
    };
    let wrong = element::problems(&r);
    if !wrong.is_empty() {
        bail!("{id}: {}", wrong.join("; "));
    }
    if write {
        element::write(&f.src, &r).map_err(|e| anyhow!("{e}"))?;
    }
    let body = element::to_text(&r).map_err(|e| anyhow!("{e}"))?;
    // What a generation's proportions will be is not known here, so the
    // fit keeps them; the candidates' list says when a stretch would fill
    // the box and by how much.
    let like_words = match (&like, like_box) {
        (Some(file), Some(b)) => format!(
            "{file}'s solid box is {}x{} at {},{} of its {}x{} canvas, and the fit_box step lands the object in it with `by = \"box\"`, which keeps the object's proportions: an object of other proportions is short of the box one way, and `gp theme element candidates` then says what `by = \"stretch\"` would stretch it by to fill the box\n",
            b[2], b[3], b[0], b[1], size[0], size[1]
        ),
        _ => String::new(),
    };
    let text = format!(
        "{} {}\n\n{body}\n{like_words}fill it in, then {}{}\n",
        if write { "wrote" } else { "would write" },
        path.display(),
        if kind == KindArg::Prompt {
            "`gp theme element generate --dry-run` shows what it would send"
        } else {
            "`gp theme element build` shows what it makes"
        },
        if write {
            ""
        } else {
            "; nothing was written: give --write"
        }
    );
    Ok(Outcome::ok(
        json!({"path": path, "record": r, "written": write, "like_box": like_box}),
        text,
    ))
}

/// The classes of [`inventory`], for a reader outside this module.
pub(crate) mod class {
    pub(crate) const POSE: &str = super::POSE;
    pub(crate) const RECIPE: &str = super::RECIPE;
    pub(crate) const DIFFERS: &str = super::DIFFERS;
    pub(crate) const RECORDED: &str = super::RECORDED;
    pub(crate) const CHANGED: &str = super::CHANGED;
    pub(crate) const ADOPTED: &str = super::ADOPTED;
    pub(crate) const ADOPTED_CHANGED: &str = super::ADOPTED_CHANGED;
}

/// One picture file a theme's art.txt draws, as `check` classes it.
pub(crate) struct Classified {
    pub file: String,
    /// One of [`class`]'s words, or `none`.
    pub class: &'static str,
    /// The element whose record names it; none for a pose's picture.
    pub element: Option<String>,
    /// The sha256 that record keeps for it.
    pub recorded: Option<String>,
    /// The file's sha256 now; None when the file is not there.
    pub sha256: Option<String>,
    /// For `differs`: how the rebuild differs, in `check`'s words.
    pub differs: Option<String>,
    /// Its record has a script step and was not run.
    pub script_not_run: bool,
    /// For such a record: when a run of `--run-scripts` proved it equal,
    /// while that proof holds ([`crate::theme_proof`]).
    pub proved: Option<String>,
    /// Why the proof it has does not hold.
    pub proof_stale: Vec<String>,
    /// The art.txt lines that name the file, each by its words before it.
    pub feeds: Vec<String>,
    /// For a pose's picture: the cell made-from.txt names for the game
    /// picture it is drawn for, and for a fit's copy under another
    /// entity's name the cell of the picture its `fit` line names beside
    /// it ([`copies_cells`]). None for a copy the record says no more of.
    pub cell: Option<String>,
}

/// A theme's pictures as `check` classes them, with what it read.
pub(crate) struct Classes {
    pub theme: PathBuf,
    pub src: PathBuf,
    pub pictures: Vec<Classified>,
    /// Every element record that could be read.
    pub records: Vec<Record>,
    /// Each input or script whose bytes changed since its record was
    /// built, as `ID: what`.
    pub since: Vec<String>,
    /// What is wrong with the records, as `check` lists it.
    pub problems: Vec<String>,
}

/// The classified pictures of a theme as data: what `gp theme element
/// check` prints, from the same [`inventory`], for `gp theme catalogue`.
/// Each record's closed steps are run as `check` runs them; no script is
/// run. Writes nothing.
pub(crate) fn classified(
    game: &str,
    theme: &str,
    theme_dir: Option<&PathBuf>,
    src: Option<&PathBuf>,
) -> Result<Classes> {
    let f = folders(game, theme, theme_dir, src)?;
    let inv = inventory(
        &f,
        Run {
            build: true,
            run_scripts: false,
            only: None,
        },
    )?;
    // The cell of each file a `cell` line's game picture is drawn with.
    let made = crate::theme_build::side_text(&f.theme, MADE_FROM).unwrap_or_default();
    let mut cells: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(rules) = ArtRules::read(&fs::read_to_string(f.theme.join("art.txt"))?) {
        let mut of: BTreeMap<String, String> = BTreeMap::new();
        for l in made_lines(&made) {
            if let MadeKind::Cell { cell, .. } = l.kind {
                for n in l.names {
                    of.entry(n).or_insert_with(|| cell.clone());
                }
            }
        }
        // A fit's copy under another entity's name is the cell's whose
        // picture its `fit` line names beside it (GitHub issue 124: a
        // copy the theme then cut for itself has other bytes than the
        // pose's picture, and no cell could be told for it).
        for (n, cell) in copies_cells(&made) {
            of.entry(n).or_insert(cell);
        }
        let held = rules.with_figure.iter().filter_map(|w| match &w.rule {
            OnRule::Pic(p) => Some(p),
            _ => None,
        });
        for p in plain_pics(&rules).chain(held) {
            let body = p.build.split_once('@').map_or(p.build.as_str(), |(b, _)| b);
            if let Some(c) = of.get(&p.build).or_else(|| of.get(body)) {
                cells.entry(p.art.art.clone()).or_insert_with(|| c.clone());
            }
        }
    }
    let pictures = inv
        .entries
        .iter()
        .map(|e| Classified {
            file: e.file.clone(),
            class: e.class,
            element: e.element.clone(),
            recorded: e.recorded.clone(),
            sha256: e.sha256.clone(),
            differs: e.diff.map(|d| match e.sizes {
                Some([a, b]) => format!(
                    "{}; the rebuild is {}x{}, the file {}x{}",
                    diff_words(&d),
                    a[0],
                    a[1],
                    b[0],
                    b[1]
                ),
                None => diff_words(&d),
            }),
            script_not_run: e.script_not_run,
            proved: e.proved.clone(),
            proof_stale: e.proof_stale.clone(),
            feeds: feeds_of(&inv.lines, &e.file),
            cell: (e.class == POSE)
                .then(|| cells.get(&e.file).cloned())
                .flatten(),
        })
        .collect();
    Ok(Classes {
        theme: f.theme,
        src: f.src,
        pictures,
        records: inv.records,
        since: inv.since,
        problems: inv.problems,
    })
}

pub fn run(cmd: &ElementCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        ElementCmd::Check {
            game,
            theme,
            only,
            strict,
            records,
            no_build,
            run_scripts,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            let build = !*no_build;
            let inv = inventory(
                &f,
                Run {
                    build,
                    run_scripts: *run_scripts,
                    only: only.as_deref(),
                },
            )?;
            let entries: Vec<&Entry> = match only {
                None => inv.entries.iter().collect(),
                Some(id) => {
                    let Some(r) = inv.records.iter().find(|r| &r.id == id) else {
                        bail!(
                            "no element {id}: {} is not there, or can't be read",
                            element::record_path(&f.src, id).display()
                        );
                    };
                    inv.entries
                        .iter()
                        .filter(|e| r.outputs.iter().any(|o| o.file == e.file))
                        .collect()
                }
            };
            let mut text = check_text(&inv, &entries, only.as_deref(), build);
            // What each run of a record's scripts leaves for the readers
            // that run none: a proof line, or the end of one.
            let mut proofs = Vec::new();
            for (id, equal) in &inv.script_runs {
                if let Some(r) = inv.records.iter().find(|r| &r.id == id) {
                    proofs.extend(crate::theme_proof::settle(&f, r, *equal)?);
                }
            }
            if !proofs.is_empty() {
                text.push_str(
                    "proofs written (gp theme catalogue and gp progress read them, and run no script):\n",
                );
                proofs
                    .iter()
                    .for_each(|l| text.push_str(&format!("  {l}\n")));
            }
            let counts: BTreeMap<&str, usize> = classes(build)
                .iter()
                .map(|c| (*c, entries.iter().filter(|e| e.class == *c).count()))
                .collect();
            // A record that can't be read, has a fault or can't be built
            // fails --strict too: for one element, only its own.
            let mine = |l: &&String| {
                only.as_deref()
                    .is_none_or(|id| l.starts_with(&format!("{id}: ")))
            };
            let failing = entries.iter().any(|e| STRICT.contains(&e.class))
                || inv.problems.iter().any(|l| mine(&l));
            // A pose's picture has no record in a theme with no pose run.
            let unrecorded: Vec<&str> = entries
                .iter()
                .filter(|e| e.class == NONE || (e.class == POSE && !inv.pose_run))
                .map(|e| e.file.as_str())
                .collect();
            if *records {
                text.push_str(&unrecorded_words(&unrecorded));
            }
            let mut o = Outcome::ok(
                json!({
                    "theme": f.theme,
                    "src": f.src,
                    "counts": counts,
                    "pictures": entries,
                    "undrawn": inv.undrawn,
                    "stale": inv.stale,
                    "problems": inv.problems,
                    "changed_since_build": inv.since,
                    "rebuild_checked": build,
                    "scripts_run": build && *run_scripts,
                    "scripts": inv.scripts.iter().filter(|s| only.as_deref().is_none_or(|id| s.element == id)).collect::<Vec<_>>(),
                    "proofs": proofs,
                    "strict": strict,
                    "records": records,
                    "unrecorded": unrecorded,
                }),
                text,
            );
            o.exit = u8::from((*strict && failing) || (*records && !unrecorded.is_empty()));
            Ok(o)
        }
        ElementCmd::Show {
            game,
            theme,
            id,
            src,
        } => {
            // The theme's own folder is not read: a folder named for it
            // stands in when only the source folder is given.
            let f = folders(game, theme, src.as_ref(), src.as_ref())?;
            let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
            let wrong = element::problems(&r);
            let mut text = format!(
                "{}: {} source, {}, {}{}\n\n{}",
                r.id,
                r.source.kind(),
                if r.steps.is_empty() {
                    "no steps".to_owned()
                } else {
                    plural(r.steps.len(), "step", "steps")
                },
                plural(r.outputs.len(), "output", "outputs"),
                if r.approved.is_some() {
                    ", approved"
                } else {
                    ""
                },
                element::to_text(&r).map_err(|e| anyhow!("{e}"))?
            );
            if !wrong.is_empty() {
                text.push_str("\nsomething wrong:\n");
                wrong
                    .iter()
                    .for_each(|w| text.push_str(&format!("  {w}\n")));
            }
            Ok(Outcome::ok(
                json!({
                    "path": element::record_path(&f.src, id),
                    "record": r,
                    "problems": wrong,
                }),
                text,
            ))
        }
        ElementCmd::Adopt {
            game,
            theme,
            files,
            id,
            why,
            made_by,
            class,
            note,
            all_unrecorded,
            plan,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            if let Some(plan) = plan {
                return adopt_plan(&f, plan, *write);
            }
            adopt(
                &f,
                &AdoptArgs {
                    files,
                    id: id.as_deref(),
                    why: *why,
                    made_by: made_by.as_deref(),
                    class: class.map(ClassArg::class),
                    note: note.as_deref().unwrap_or(""),
                    all_unrecorded: *all_unrecorded,
                    write: *write,
                },
            )
        }
        ElementCmd::AdoptShipped {
            game,
            theme,
            why,
            by,
            at,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            shipped::adopt_shipped(
                &f,
                &element::Kept {
                    by: by.clone().unwrap_or_else(|| "owner".to_owned()),
                    at: at.clone().unwrap_or_else(today),
                    why: why.trim().to_owned(),
                },
                *write,
            )
        }
        ElementCmd::Keep {
            game,
            theme,
            ids,
            why,
            by,
            at,
            plan,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            keep(
                &f,
                &KeepArgs {
                    ids,
                    why: why.as_deref(),
                    by: by.as_deref(),
                    at: at.as_deref(),
                    plan: plan.as_deref(),
                    write: *write,
                },
            )
        }
        ElementCmd::Build {
            game,
            theme,
            ids,
            write,
            run_scripts,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            build(&f, ids, *write, *run_scripts)
        }
        ElementCmd::Repoint {
            game,
            theme,
            ids,
            write,
            src,
            theme_dir,
        } => {
            // No picture of the theme is read: with --src alone that
            // folder stands in for the theme's.
            let f = folders(
                game,
                theme,
                theme_dir.as_ref().or(src.as_ref()),
                src.as_ref(),
            )?;
            crate::theme_element_repoint::repoint(
                &f,
                &crate::theme_element_repoint::Repoint {
                    game,
                    theme,
                    ids,
                    write: *write,
                    src: src.as_deref(),
                    theme_dir: theme_dir.as_deref(),
                },
            )
        }
        ElementCmd::New {
            game,
            theme,
            id,
            kind,
            out,
            like,
            outline,
            shown_with,
            write,
            src,
            theme_dir,
        } => {
            // The theme's folder is read only for art.txt's lines: with
            // --src alone, a folder that has none stands in.
            let f = folders(
                game,
                theme,
                theme_dir.as_ref().or(src.as_ref()),
                src.as_ref(),
            )?;
            new(
                &f,
                id,
                *kind,
                out,
                like.as_deref(),
                *outline,
                shown_with,
                *write,
            )
        }
        ElementCmd::Generate {
            game,
            theme,
            id,
            models,
            count,
            dry_run,
            yes,
            budget,
            run,
            src,
            theme_dir,
            api,
            poll_ms,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            crate::theme_element_item::generate(
                &f,
                &crate::theme_element_item::Generate {
                    game,
                    theme,
                    id,
                    models,
                    count: *count,
                    dry_run: *dry_run,
                    yes: *yes,
                    budget: *budget,
                    run: run.as_deref(),
                    api,
                    poll_ms: *poll_ms,
                    seed: None,
                },
                paths,
                None,
            )
        }
        ElementCmd::Candidates {
            game,
            theme,
            id,
            rebuild,
            write,
            in_place,
            candidate,
            output,
            src,
            theme_dir,
        } => {
            // The list reads no picture of the theme, so with --src alone
            // that folder stands in; a rebuild measures against the
            // theme's pictures and takes the theme's own folder, and so
            // does the picture of an output in place.
            let stand_in = if *rebuild || in_place.is_some() {
                None
            } else {
                src.as_ref()
            };
            let f = folders(game, theme, theme_dir.as_ref().or(stand_in), src.as_ref())?;
            if let Some(to) = in_place {
                let v = crate::theme_element_place::in_place(
                    &f,
                    id,
                    output.as_deref(),
                    candidate.as_deref(),
                )?;
                fs::write(to, v.picture.png())
                    .with_context(|| format!("writing {}", to.display()))?;
                let mut json = v.json;
                json["wrote"] = json!(to);
                return Ok(Outcome::ok(
                    json,
                    format!("{}wrote {}\n", v.text, to.display()),
                ));
            }
            crate::theme_element_item::candidates(&f, id, *rebuild, *write)
        }
        ElementCmd::Approve {
            game,
            theme,
            id,
            candidate,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            // A candidate nudged past its edge grows the border first.
            if let (true, Some(c)) = (*write, candidate.as_deref()) {
                crate::theme_element_grow::grow_to_keep(&f, id, c, &[])?;
            }
            crate::theme_element_item::approve(&f, id, candidate.as_deref(), *write)
        }
        ElementCmd::Grow {
            game,
            theme,
            id,
            output,
            left,
            top,
            right,
            bottom,
            to_fit,
            copy,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            let sides = match to_fit {
                Some(c) => crate::theme_element_grow::fit_sides(&f, id, c, output.as_deref())?,
                None => [*left, *top, *right, *bottom],
            };
            crate::theme_element_grow::grow(&f, id, output.as_deref(), sides, copy, *write)
        }
        ElementCmd::Nudge {
            game,
            theme,
            id,
            candidate,
            by,
            scale,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            let mut o = crate::theme_element_item::nudge(
                &f,
                id,
                candidate,
                element::Nudge {
                    by: *by,
                    scale: *scale,
                },
                *write,
            )?;
            // Past the edge, the border grows to keep it.
            if *write
                && let Some(g) = crate::theme_element_grow::grow_to_keep(&f, id, candidate, &[])?
            {
                o.text.push_str(&g.text);
                o.json["grown"] = g.json;
            }
            Ok(o)
        }
        ElementCmd::Original {
            game,
            theme,
            id,
            out,
            outline,
            output,
            rom,
            run,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
            let file = match output {
                Some(o) if r.outputs.iter().any(|x| &x.file == o) => o.clone(),
                Some(o) => bail!("element {id} writes no output {o}"),
                None => r
                    .outputs
                    .first()
                    .map(|o| o.file.clone())
                    .ok_or_else(|| anyhow!("element {id} has no output"))?,
            };
            let run = run
                .clone()
                .unwrap_or_else(|| gp_mcp::pose::run_dir(&paths.home, game, theme));
            let k = match crate::theme_element_original::find_for(
                paths,
                &f,
                game,
                &run,
                &file,
                rom.as_deref(),
            ) {
                Ok(k) => k,
                Err(why) => {
                    return Ok(Outcome {
                        json: json!({"element": id, "output": file, "original": null, "why": why}),
                        text: format!("{id}: gp has no original of {file}: {why}\n"),
                        exit: 1,
                    });
                }
            };
            let m = &k.made;
            let mut text = format!(
                "{id}: the original of {file}, {} by {}, sha256 {}\n  {}\n  kept at {} (the game's own art: in the run folder alone, never in the theme, its source folder or a repository)\n",
                m.size[0],
                m.size[1],
                short(&m.sha256),
                m.says,
                k.file.display()
            );
            if let Some(why) = &k.stale {
                text.push_str(&format!("  {why}\n"));
            }
            let img = Rgba::load(&k.file).map_err(|e| anyhow!("{e}"))?;
            let (sil, no_silhouette) = crate::theme_element_original::silhouette(&img, &m.ground);
            if let Some(why) = &no_silhouette {
                text.push_str(&format!("  its silhouette: {why}\n"));
            }
            let mut json = json!({
                "element": id, "output": file, "original": k.file, "sha256": m.sha256,
                "size": m.size, "screen": m.screen, "box": m.at, "mirrored": m.mirrored,
                "rule": m.rule, "places": m.places, "says": m.says, "stale": k.stale,
                "ground": m.ground,
                "no_silhouette": no_silhouette,
            });
            if let Some(to) = out {
                let dir = to.parent().filter(|d| !d.as_os_str().is_empty());
                let at = crate::theme_board::existing(dir.unwrap_or(std::path::Path::new(".")));
                if let Some(repo) = crate::theme_board::in_repo(&at) {
                    bail!(
                        "{} is inside the repository {}: the original is the game's own art, which never goes in a repository",
                        to.display(),
                        repo.display()
                    );
                }
                if let Some(d) = dir {
                    fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
                }
                let png = if *outline { sil.png() } else { img.png() };
                fs::write(to, png).with_context(|| format!("writing {}", to.display()))?;
                json["wrote"] = json!(to);
                text.push_str(&format!(
                    "wrote {} ({}; a picture of your ROM's game, never to commit)\n",
                    to.display(),
                    if *outline {
                        "its silhouette"
                    } else {
                        "the original"
                    }
                ));
            }
            Ok(Outcome::ok(json, text))
        }
    }
}

/// `--by DX,DY`: two whole numbers, either may be negative.
fn parse_by(s: &str) -> Result<[i32; 2], String> {
    let (x, y) = s
        .split_once(',')
        .ok_or_else(|| format!("{s:?} is not DX,DY"))?;
    let n = |v: &str| {
        v.trim()
            .parse::<i32>()
            .map_err(|_| format!("{v:?} in {s:?} is not a whole number"))
    };
    Ok([n(x)?, n(y)?])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn paths(d: &Path) -> Paths {
        let home = d.join("home");
        Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        }
    }

    /// A PNG of one colour, `w` by `h`.
    fn png(p: &Path, w: u32, h: u32, c: [u8; 4]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut img = gp_theme::pix::Rgba::new(w, h);
        img.pixels.iter_mut().for_each(|x| *x = c);
        fs::write(p, img.png()).unwrap();
    }

    /// A made-up theme of six pictures art.txt draws, one of each class,
    /// and one file nothing draws: `theme/` and `src/` under `d`.
    ///
    /// - art/hero.png: a pose's (made-from.txt's `cell` line).
    /// - art/lamp.png: recorded (a drawn record with its hash).
    /// - art/door.png: changed (a derived record with another hash).
    /// - art/wall.png: adopted. art/rug.png: adopted, then changed.
    /// - art/cup.png: none. art/spare.png: drawn by nothing.
    fn made_up(d: &Path) -> (PathBuf, PathBuf) {
        let (theme, src) = (d.join("theme"), d.join("src"));
        let art = "gp-art 1\nscale 4\n\
            pic frame-0-0.png art/hero.png 16 16 0 0\n\
            pic frame-1-0.png art/lamp.png 16 16 0 0\n\
            pic frame-2-0.png art/door.png 16 16 0 0\n\
            pic frame-3-0.png art/wall.png 16 16 0 0\n\
            pic frame-4-0.png art/rug.png 16 16 0 0\n\
            pic frame-5-0.png art/cup.png 16 16 0 0\n";
        for (n, name) in ["hero", "lamp", "door", "wall", "rug", "cup", "spare"]
            .iter()
            .enumerate()
        {
            png(
                &theme.join(format!("art/{name}.png")),
                8,
                4 + n as u32,
                [n as u8 * 30, 10, 10, 255],
            );
        }
        fs::write(theme.join("art.txt"), art).unwrap();
        fs::write(
            theme.join(MADE_FROM),
            "gp-made-from 1\nsheets sheets.json\ncell sheet-01 R01 frame-0-0.png\nplaced frame-5-0.png\n",
        )
        .unwrap();
        let sha =
            |name: &str| element::sha_of(&fs::read(theme.join(format!("art/{name}.png"))).unwrap());
        let out = |name: &str, from: &str, n: u32, sha256: String| element::Output {
            file: format!("art/{name}.png"),
            from: from.to_owned(),
            size: [8, 4 + n],
            sha256,
            feeds: vec![format!("pic frame-{n}-0.png")],
        };
        let lamp = Record {
            id: "lamp".into(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Drawn(element::Drawn {
                canvas: [8, 5],
                draw: vec![element::Shape::Fill {
                    color: "1e0a0a".into(),
                }],
            }),
            steps: Vec::new(),
            outputs: vec![out("lamp", element::SOURCE, 1, sha("lamp"))],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        };
        let door = Record {
            id: "door".into(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Derived(element::Derived {
                inputs: vec![element::Input {
                    name: "lamp".into(),
                    sha256: sha("lamp"),
                    from: "element:lamp#art/lamp.png".into(),
                }],
            }),
            steps: vec![element::Step::Flip {
                on: "lamp".into(),
                name: "door".into(),
                across: element::Across::X,
            }],
            // Not the file's hash.
            outputs: vec![out("door", "door", 2, "0".repeat(64))],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        };
        let adopted = |name: &str, n: u32| Record {
            id: name.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Adopted(element::Adopted {
                why: element::Why::Hand,
                made_by: String::new(),
                script_sha256: String::new(),
                near: None,
            }),
            steps: Vec::new(),
            outputs: vec![out(name, element::SHIPPED, n, sha(name))],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        };
        for r in [lamp, door, adopted("wall", 3), adopted("rug", 4)] {
            assert_eq!(element::problems(&r), Vec::<String>::new());
            element::write(&src, &r).unwrap();
        }
        // The rug edited after it was adopted.
        png(&theme.join("art/rug.png"), 8, 8, [1, 2, 3, 255]);
        (theme, src)
    }

    fn check(theme: &Path, src: &Path, only: Option<&str>, strict: bool) -> ElementCmd {
        ElementCmd::Check {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            only: only.map(str::to_owned),
            strict,
            records: false,
            no_build: true,
            run_scripts: false,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    fn adopt_cmd(
        theme: &Path,
        src: &Path,
        files: &[&str],
        id: Option<&str>,
        all: bool,
        write: bool,
    ) -> ElementCmd {
        ElementCmd::Adopt {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            files: files.iter().map(|f| (*f).to_owned()).collect(),
            id: id.map(str::to_owned),
            why: None,
            made_by: None,
            class: None,
            note: None,
            all_unrecorded: all,
            plan: None,
            write,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    fn class_of(o: &Outcome, file: &str) -> String {
        o.json["pictures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["file"] == file)
            .unwrap_or_else(|| panic!("{file} in {}", o.json))["class"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// GitHub issue 101: a made-up theme of six pictures, one of each
    /// class, is sorted by `check` into its classes with the counts, the
    /// file nothing draws and a record's feed art.txt no longer has are
    /// listed, and --strict alone sets the exit code.
    #[test]
    fn check_sorts_a_themes_pictures_into_their_classes_with_the_counts() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        let o = run(&check(&theme, &src, None, false), &p).unwrap();
        for (file, class) in [
            ("art/hero.png", "pose"),
            ("art/lamp.png", "recorded"),
            ("art/door.png", "changed"),
            ("art/wall.png", "adopted"),
            ("art/rug.png", "adopted, changed"),
            ("art/cup.png", "none"),
        ] {
            assert_eq!(class_of(&o, file), class, "{file}\n{}", o.text);
        }
        for c in HASH_CLASSES {
            assert_eq!(o.json["counts"][c], 1, "{c}");
        }
        assert_eq!(o.exit, 0);
        assert_eq!(o.json["rebuild_checked"], false);
        assert!(
            o.text.starts_with(
                "6 pictures art.txt draws: 1 pose; 1 recorded; 1 changed; 1 adopted; 1 adopted, changed; 1 none\n"
            ),
            "{}",
            o.text
        );
        assert!(o.text.contains("no record was run"), "{}", o.text);
        assert!(
            o.text.contains("  art/lamp.png  element lamp\n"),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("  art/door.png  element door: recorded 000000000000, the file is "),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("  art/wall.png  element wall\n"),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("  art/rug.png  element rug: recorded "),
            "{}",
            o.text
        );
        assert!(o.text.contains("  art/cup.png\n"), "{}", o.text);
        // A pose's picture is counted and not listed.
        assert!(!o.text.contains("art/hero.png"), "{}", o.text);
        assert!(
            o.text
                .contains("theme files nothing draws:\n  art/spare.png\n"),
            "{}",
            o.text
        );
        assert_eq!(o.json["undrawn"], json!(["art/spare.png"]));
        assert_eq!(o.json["stale"], json!([]));
        assert!(!o.text.contains("no longer has"), "{}", o.text);
        assert_eq!(o.json["problems"], json!([]));
        // --strict: 1 while a picture is none, changed or adopted and
        // changed, and the same words.
        let s = run(&check(&theme, &src, None, true), &p).unwrap();
        assert_eq!(s.exit, 1);
        assert_eq!(s.text, o.text);
        // One element's pictures only.
        let one = run(&check(&theme, &src, Some("wall"), true), &p).unwrap();
        assert_eq!(one.exit, 0);
        assert!(
            one.text.starts_with(
                "1 picture of element wall: 0 pose; 0 recorded; 0 changed; 1 adopted; "
            ),
            "{}",
            one.text
        );
        assert!(!one.text.contains("spare"), "{}", one.text);
        assert_eq!(
            run(&check(&theme, &src, Some("door"), true), &p)
                .unwrap()
                .exit,
            1
        );
        assert!(run(&check(&theme, &src, Some("gate"), false), &p).is_err());
        // art.txt draws the wall for another game picture now: the
        // record's feed is a line it no longer has.
        let art = fs::read_to_string(theme.join("art.txt")).unwrap();
        fs::write(
            theme.join("art.txt"),
            art.replace("pic frame-3-0.png", "pic frame-9-0.png"),
        )
        .unwrap();
        let o = run(&check(&theme, &src, None, false), &p).unwrap();
        assert!(
            o.text.contains(
                "records that feed a line art.txt no longer has:\n  wall: art/wall.png feeds `pic frame-3-0.png`, a line art.txt no longer has\n"
            ),
            "{}",
            o.text
        );
        assert_eq!(class_of(&o, "art/wall.png"), "adopted");
        // A record that can't be read and one with a fault are named.
        fs::write(
            element::dir(&src).join("odd.toml"),
            "format = \"gp-element 1\"\nid = \"odd\"\n",
        )
        .unwrap();
        let mut bad = element::read(&src, "lamp").unwrap();
        bad.id = "twin".into();
        element::write(&src, &bad).unwrap();
        let o = run(&check(&theme, &src, None, false), &p).unwrap();
        assert!(
            o.text.contains("records with something wrong:\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("odd.toml"), "{}", o.text);
        assert!(
            o.text
                .contains("output art/lamp.png is written by two records, lamp and twin"),
            "{}",
            o.text
        );
        assert_eq!(o.exit, 0);
    }

    /// --strict passes once every picture is a pose's, recorded or
    /// adopted with its hash.
    #[test]
    fn strict_exits_1_until_no_picture_is_none_or_changed() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        let strict =
            |theme: &Path, src: &Path| run(&check(theme, src, None, true), &p).unwrap().exit;
        assert_eq!(strict(&theme, &src), 1);
        // The cup adopted: two classes still fail.
        run(
            &adopt_cmd(&theme, &src, &["art/cup.png"], None, false, true),
            &p,
        )
        .unwrap();
        assert_eq!(strict(&theme, &src), 1);
        // The door's and the rug's records given the files' hashes.
        for id in ["door", "rug"] {
            let mut r = element::read(&src, id).unwrap();
            r.outputs[0].sha256 =
                element::sha_of(&fs::read(theme.join(&r.outputs[0].file)).unwrap());
            if id == "rug" {
                r.outputs[0].size = [8, 8];
            }
            element::write(&src, &r).unwrap();
            if id == "door" {
                assert_eq!(strict(&theme, &src), 1);
            }
        }
        let o = run(&check(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.starts_with("6 pictures art.txt draws: 1 pose; 2 recorded; 0 changed; 3 adopted; 0 adopted, changed; 0 none\n"),
            "{}",
            o.text
        );
    }

    /// Without --write, adopt lists the record it would write and writes
    /// nothing; with it the record holds the file's hash and size and the
    /// line it feeds, check names the picture adopted, and a change to
    /// the file after is named.
    #[test]
    fn adopt_lists_without_write_and_its_record_makes_the_picture_adopted() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        let before = crate::theme_look::files_under(d.path());
        let o = run(
            &adopt_cmd(&theme, &src, &["theme/art/cup.png"], None, false, false),
            &p,
        )
        .unwrap();
        assert_eq!(o.json["written"], false);
        assert!(o.text.contains("would write "), "{}", o.text);
        assert!(
            o.text
                .contains("elements/cup.toml: adopted (lost), art/cup.png 8x9 "),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("1 record would be written; nothing was written: give --write"),
            "{}",
            o.text
        );
        assert_eq!(crate::theme_look::files_under(d.path()), before);
        assert!(!element::record_path(&src, "cup").exists());
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/cup.png"), "none");

        let o = run(
            &adopt_cmd(&theme, &src, &["art/cup.png"], None, false, true),
            &p,
        )
        .unwrap();
        assert_eq!(o.json["written"], true);
        assert!(o.text.contains("1 record written"), "{}", o.text);
        let r = element::read(&src, "cup").unwrap();
        let bytes = fs::read(theme.join("art/cup.png")).unwrap();
        assert_eq!(
            r.outputs,
            [element::Output {
                file: "art/cup.png".into(),
                from: "shipped".into(),
                size: [8, 9],
                sha256: element::sha_of(&bytes),
                feeds: vec!["pic frame-5-0.png".into()],
            }]
        );
        assert_eq!(
            r.source,
            Source::Adopted(element::Adopted {
                why: element::Why::Lost,
                made_by: String::new(),
                script_sha256: String::new(),
                near: None,
            })
        );
        // No other file of the theme or its source folder changed.
        let mut after = crate::theme_look::files_under(d.path());
        after.retain(|f| f != "src/elements/cup.toml");
        assert_eq!(after, before);
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/cup.png"), "adopted");
        assert_eq!(c.json["counts"]["none"], 0);
        assert_eq!(c.json["stale"], json!([]));
        // `show` prints the record.
        let s = run(
            &ElementCmd::Show {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                id: "cup".into(),
                src: Some(src.clone()),
            },
            &p,
        )
        .unwrap();
        assert!(s.text.starts_with("cup: adopted source, no steps, 1 output\n\nformat = \"gp-element 2\"\nid = \"cup\"\n"), "{}", s.text);
        assert!(s.text.contains("why = \"lost\""), "{}", s.text);
        assert_eq!(s.json["record"]["output"][0]["file"], "art/cup.png");
        let none = ElementCmd::Show {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            id: "gate".into(),
            src: Some(src.clone()),
        };
        assert!(run(&none, &p).is_err());
        // Adopted twice: refused, and the record is as it was.
        let was = fs::read(element::record_path(&src, "cup")).unwrap();
        let e = run(
            &adopt_cmd(&theme, &src, &["art/cup.png"], None, false, true),
            &p,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("element cup already names it"), "{e}");
        assert_eq!(fs::read(element::record_path(&src, "cup")).unwrap(), was);
        // The file edited after: check names it.
        png(&theme.join("art/cup.png"), 8, 9, [9, 9, 9, 255]);
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/cup.png"), "adopted, changed");
        // A recorded picture edited is named changed.
        assert_eq!(class_of(&c, "art/lamp.png"), "recorded");
        png(&theme.join("art/lamp.png"), 8, 5, [9, 9, 9, 255]);
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/lamp.png"), "changed");
        assert!(
            c.text.contains("  art/lamp.png  element lamp: recorded "),
            "{}",
            c.text
        );
    }

    /// --all-unrecorded adopts exactly the pictures with no record, never
    /// a pose's; a pose's picture, a file nothing draws and a taken id
    /// are refused by name; --id makes one record of several files, and
    /// --made-by a script kept in the source folder keeps its hash.
    #[test]
    fn all_unrecorded_adopts_the_pictures_with_no_record_and_never_a_poses() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        // Two more unrecorded pictures, one in another folder with the
        // cup's name.
        let mut art = fs::read_to_string(theme.join("art.txt")).unwrap();
        art.push_str("pic frame-6-0.png art/Sky Blue.png 16 16 0 0\npic frame-7-0.png pieces/cup.png 16 16 0 0\npic frame-8-0.png pieces/cup.png 16 16 0 0\n");
        let art = art.replace("art/Sky Blue.png", "art/Sky_Blue.png");
        fs::write(theme.join("art.txt"), art).unwrap();
        png(&theme.join("art/Sky_Blue.png"), 4, 4, [0, 0, 200, 255]);
        png(&theme.join("pieces/cup.png"), 4, 6, [0, 200, 0, 255]);
        let ids = |src: &Path| -> Vec<String> {
            element::read_all(src).0.into_iter().map(|r| r.id).collect()
        };
        let had = ids(&src);
        let o = run(&adopt_cmd(&theme, &src, &[], None, true, false), &p).unwrap();
        assert!(o.text.contains("3 records would be written"), "{}", o.text);
        assert_eq!(ids(&src), had);
        let o = run(&adopt_cmd(&theme, &src, &[], None, true, true), &p).unwrap();
        assert!(o.text.contains("3 records written"), "{}", o.text);
        let new: Vec<String> = ids(&src).into_iter().filter(|i| !had.contains(i)).collect();
        // The second cup takes its folder's name too.
        assert_eq!(new, ["cup", "pieces-cup", "sky_blue"]);
        assert_eq!(
            element::read(&src, "pieces-cup").unwrap().outputs[0].feeds,
            ["pic frame-7-0.png", "pic frame-8-0.png"]
        );
        // No record names the pose's picture, and the records that were
        // there are as they were.
        let (all, unread) = element::read_all(&src);
        assert!(unread.is_empty());
        assert!(
            all.iter()
                .all(|r| r.outputs.iter().all(|o| o.file != "art/hero.png"))
        );
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/hero.png"), "pose");
        assert_eq!(c.json["counts"]["none"], 0);
        assert_eq!(c.json["counts"]["adopted"], 4);
        assert_eq!(c.json["counts"]["changed"], 1);
        assert_eq!(c.json["counts"]["adopted, changed"], 1);
        // Nothing left: said, and nothing written.
        let o = run(&adopt_cmd(&theme, &src, &[], None, true, true), &p).unwrap();
        assert!(o.text.contains("nothing to adopt"), "{}", o.text);

        let refused = |files: &[&str], id: Option<&str>| {
            run(&adopt_cmd(&theme, &src, files, id, false, true), &p)
                .err()
                .unwrap()
                .to_string()
        };
        assert!(refused(&["art/hero.png"], None).contains("is a pose's picture"));
        assert!(refused(&["art/spare.png"], None).contains("art.txt draws no such file"));
        assert!(refused(&["art/lamp.png"], None).contains("element lamp already names it"));
        assert!(refused(&[], None).contains("--all-unrecorded"));
        assert_eq!(ids(&src).len(), had.len() + 3);

        // One record of two files, made by a kept script.
        let d2 = tempfile::tempdir().unwrap();
        let (theme, src) = made_up(d2.path());
        let mut art = fs::read_to_string(theme.join("art.txt")).unwrap();
        art.push_str("pic frame-6-0.png art/sky.png 16 16 0 0\n");
        fs::write(theme.join("art.txt"), art).unwrap();
        png(&theme.join("art/sky.png"), 4, 4, [0, 0, 200, 255]);
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(src.join("scripts/props.py"), "print('props')\n").unwrap();
        let group = |id: &str, write: bool| ElementCmd::Adopt {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            files: vec!["art/cup.png".into(), "art/sky.png".into()],
            id: Some(id.to_owned()),
            why: None,
            made_by: Some("scripts/props.py".into()),
            class: None,
            note: None,
            all_unrecorded: false,
            plan: None,
            write,
            src: Some(src.clone()),
            theme_dir: Some(theme.clone()),
        };
        assert!(
            run(&group("lamp", true), &p)
                .err()
                .unwrap()
                .to_string()
                .contains("element lamp has a record")
        );
        assert!(run(&group("Props", true), &p).is_err());
        run(&group("props", true), &p).unwrap();
        let r = element::read(&src, "props").unwrap();
        assert_eq!(r.outputs.len(), 2);
        assert_eq!(
            r.source,
            Source::Adopted(element::Adopted {
                why: element::Why::Script,
                made_by: "scripts/props.py".into(),
                script_sha256: element::sha_of(b"print('props')\n"),
                near: None,
            })
        );
        let c = run(&check(&theme, &src, Some("props"), true), &p).unwrap();
        assert_eq!(c.exit, 0);
        assert_eq!(c.json["counts"]["adopted"], 2);
    }

    /// The made-up theme with four more pictures that have no record
    /// (art/sky.png, art/hill.png, art/brick.png, art/tile.png) and a
    /// script kept in the source folder.
    fn made_up_for_a_plan(d: &Path) -> (PathBuf, PathBuf) {
        let (theme, src) = made_up(d);
        let mut art = fs::read_to_string(theme.join("art.txt")).unwrap();
        for (n, name) in ["sky", "hill", "brick", "tile"].iter().enumerate() {
            art.push_str(&format!(
                "pic frame-{}-0.png art/{name}.png 16 16 0 0\n",
                n + 6
            ));
            png(
                &theme.join(format!("art/{name}.png")),
                4,
                4 + n as u32,
                [0, n as u8 * 40, 200, 255],
            );
        }
        fs::write(theme.join("art.txt"), art).unwrap();
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(src.join("scripts/props.py"), "print('props')\n").unwrap();
        (theme, src)
    }

    fn plan_cmd(theme: &Path, src: &Path, plan: &Path, write: bool) -> ElementCmd {
        ElementCmd::Adopt {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            files: Vec::new(),
            id: None,
            why: None,
            made_by: None,
            class: None,
            note: None,
            all_unrecorded: false,
            plan: Some(plan.to_owned()),
            write,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    /// Every file under `d` with its bytes.
    fn files_under(d: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut todo = vec![d.to_owned()];
        while let Some(dir) = todo.pop() {
            for e in fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.insert(p.clone(), fs::read(&p).unwrap());
                }
            }
        }
        out
    }

    /// GitHub issue 101: a plan of three groups is listed without --write
    /// with nothing written, and with it gives three adopted records with
    /// each group's why, made-by, class and note and its files' hashes;
    /// check then calls their pictures adopted, a group's keys adopt does
    /// not read are named once, and no file that was there is changed.
    #[test]
    fn a_plan_of_three_groups_is_listed_then_written_as_three_records() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up_for_a_plan(d.path());
        let groups = json!([
            {"id": "cups", "files": ["art/cup.png"], "why": "hand", "class": "item",
             "note": "The cup on the shelf.", "sure": true, "rom": "none"},
            {"id": "skies", "files": ["theme/art/sky.png", "art/hill.png", "art/sky.png"],
             "why": "lost", "inputs_kind": "unknown", "sure": false},
            {"id": "tiles", "files": ["art/brick.png", "art/tile.png"], "why": "script",
             "made_by": "scripts/props.py", "class": "block", "note": "Laid in rows."},
        ]);
        let plan = d.path().join("plan.json");
        fs::write(
            &plan,
            json!({"theme": "hilltop", "found": 5, "groups": groups}).to_string(),
        )
        .unwrap();
        let before = files_under(d.path());

        // The dry run: the three groups and the totals, and no file new
        // or changed.
        let o = run(&plan_cmd(&theme, &src, &plan, false), &p).unwrap();
        assert_eq!(
            o.text,
            "would write cups: 1 picture, adopted (hand), class item\n\
             would write skies: 2 pictures, adopted (lost), class none\n\
             would write tiles: 2 pictures, adopted (script), class block\n\
             3 records of 5 pictures would be written; nothing was written: give --write\n\
             ignored keys of the plan's groups: inputs_kind, rom, sure\n"
        );
        assert_eq!(o.exit, 0);
        assert_eq!(o.json["written"], false);
        assert_eq!(
            o.json["ignored_keys"],
            json!(["inputs_kind", "rom", "sure"])
        );
        let listed = o.json["records"].as_array().unwrap();
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0]["class"], "item");
        assert_eq!(listed[1]["output"].as_array().unwrap().len(), 2);
        assert_eq!(files_under(d.path()), before);

        // A plan that is the list alone reads the same.
        let bare = d.path().join("bare.json");
        fs::write(&bare, groups.to_string()).unwrap();
        let b = run(&plan_cmd(&theme, &src, &bare, false), &p).unwrap();
        assert_eq!(b.text, o.text);
        fs::remove_file(&bare).unwrap();

        // Written: three new records, and every file that was there as it
        // was.
        let w = run(&plan_cmd(&theme, &src, &plan, true), &p).unwrap();
        assert_eq!(
            w.text,
            o.text.replace("would write ", "wrote ").replace(
                "would be written; nothing was written: give --write",
                "written"
            )
        );
        assert_eq!(w.json["written"], true);
        assert_eq!(w.json["records"], o.json["records"]);
        let after = files_under(d.path());
        let new: Vec<&PathBuf> = after.keys().filter(|k| !before.contains_key(*k)).collect();
        assert_eq!(
            new,
            [
                &src.join("elements/cups.toml"),
                &src.join("elements/skies.toml"),
                &src.join("elements/tiles.toml")
            ]
        );
        assert!(before.iter().all(|(k, v)| after.get(k) == Some(v)));

        let sha =
            |name: &str| element::sha_of(&fs::read(theme.join(format!("art/{name}.png"))).unwrap());
        let cups = element::read(&src, "cups").unwrap();
        assert_eq!(cups.class, Some(element::Class::Item));
        assert_eq!(cups.note, "The cup on the shelf.");
        assert_eq!(
            cups.source,
            Source::Adopted(element::Adopted {
                why: element::Why::Hand,
                made_by: String::new(),
                script_sha256: String::new(),
                near: None,
            })
        );
        assert_eq!(cups.outputs.len(), 1);
        assert_eq!(cups.outputs[0].sha256, sha("cup"));
        assert_eq!(cups.outputs[0].feeds, ["pic frame-5-0.png"]);
        let skies = element::read(&src, "skies").unwrap();
        assert_eq!((skies.class, skies.note.as_str()), (None, ""));
        let of = |r: &Record| -> Vec<(String, String, [u32; 2])> {
            r.outputs
                .iter()
                .map(|o| (o.file.clone(), o.sha256.clone(), o.size))
                .collect()
        };
        assert_eq!(
            of(&skies),
            [
                ("art/sky.png".to_owned(), sha("sky"), [4, 4]),
                ("art/hill.png".to_owned(), sha("hill"), [4, 5])
            ]
        );
        let tiles = element::read(&src, "tiles").unwrap();
        assert_eq!(tiles.class, Some(element::Class::Block));
        assert_eq!(tiles.note, "Laid in rows.");
        assert_eq!(
            tiles.source,
            Source::Adopted(element::Adopted {
                why: element::Why::Script,
                made_by: "scripts/props.py".into(),
                script_sha256: element::sha_of(b"print('props')\n"),
                near: None,
            })
        );
        assert_eq!(
            of(&tiles),
            [
                ("art/brick.png".to_owned(), sha("brick"), [4, 6]),
                ("art/tile.png".to_owned(), sha("tile"), [4, 7])
            ]
        );
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        for name in ["cup", "sky", "hill", "brick", "tile"] {
            assert_eq!(
                class_of(&c, &format!("art/{name}.png")),
                "adopted",
                "{name}"
            );
        }
        assert_eq!(c.json["counts"]["none"], 0);
        assert_eq!(c.json["counts"]["adopted"], 6);
        assert!(
            c.json["problems"].as_array().unwrap().is_empty(),
            "{}",
            c.text
        );

        // The same plan again: every group's id has a record now, and its
        // files are a record's, so all three are refused and nothing
        // changes.
        let again = run(&plan_cmd(&theme, &src, &plan, true), &p).unwrap();
        assert_eq!(again.exit, 1);
        assert!(
            again
                .text
                .starts_with("3 of 3 groups refused; nothing was written:\n"),
            "{}",
            again.text
        );
        assert_eq!(files_under(d.path()), after);
    }

    /// One bad group of three, each refusal in turn: with --write nothing
    /// is written, the exit is 1, and the group is named with why. A file
    /// or an id in two groups is refused too, and every refusal of a plan
    /// is listed, not the first alone.
    #[test]
    fn a_plan_with_a_refused_group_writes_nothing_and_names_the_group_and_why() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up_for_a_plan(d.path());
        let plan = d.path().join("plan.json");
        let before = files_under(d.path());
        let good = |id: &str, file: &str| json!({"id": id, "files": [file], "why": "hand"});
        let run_plan = |groups: serde_json::Value| -> Outcome {
            fs::write(&plan, groups.to_string()).unwrap();
            let o = run(&plan_cmd(&theme, &src, &plan, true), &p).unwrap();
            fs::remove_file(&plan).unwrap();
            // Nothing written, whatever was refused.
            assert_eq!(files_under(d.path()), before, "{}", o.text);
            o
        };
        let lamp_toml = src.join("elements/lamp.toml");
        let cases: Vec<(serde_json::Value, String)> = vec![
            (
                good("heroes", "art/hero.png"),
                "group 2 (heroes): art/hero.png is a pose's picture".to_owned(),
            ),
            (
                good("lamps", "art/lamp.png"),
                format!(
                    "group 2 (lamps): art/lamp.png: element lamp already names it. Its record is {}",
                    lamp_toml.display()
                ),
            ),
            (
                good("spares", "art/spare.png"),
                "group 2 (spares): art/spare.png: art.txt draws no such file".to_owned(),
            ),
            (
                good("lamp", "art/hill.png"),
                format!(
                    "group 2 (lamp): element lamp has a record, {}: adopt writes a new record and changes none",
                    lamp_toml.display()
                ),
            ),
            (
                good("cups", "art/hill.png"),
                "group 2 (cups): the id cups is group 1's too".to_owned(),
            ),
            (
                good("hills", "theme/art/cup.png"),
                "group 2 (hills): art/cup.png is in group 1 too".to_owned(),
            ),
            (
                good("Hills", "art/hill.png"),
                "group 2 (Hills): \"Hills\" can't name an element".to_owned(),
            ),
            (
                json!({"id": "hills", "files": ["art/hill.png"], "why": "hand", "class": "prop"}),
                "group 2 (hills): its `class` is \"prop\": `item` or `block`".to_owned(),
            ),
            (
                json!({"id": "hills", "files": ["art/hill.png"], "why": "found"}),
                "group 2 (hills): its `why` is \"found\": one of `hand`, `script`, `lost`"
                    .to_owned(),
            ),
            (
                json!({"id": "hills", "files": ["art/hill.png"]}),
                "group 2 (hills): it has no `why`".to_owned(),
            ),
            (
                json!({"id": "hills", "files": [], "why": "hand"}),
                "group 2 (hills): its `files` is empty".to_owned(),
            ),
            (
                json!({"files": ["art/hill.png"], "why": "hand"}),
                "group 2: it has no `id`".to_owned(),
            ),
            (
                json!("hills"),
                "group 2: it is \"hills\", not a group".to_owned(),
            ),
        ];
        for (bad, why) in cases {
            let o = run_plan(json!([
                good("cups", "art/cup.png"),
                bad,
                good("skies", "art/sky.png")
            ]));
            assert_eq!(o.exit, 1, "{}", o.text);
            assert!(
                o.text
                    .starts_with("1 of 3 groups refused; nothing was written:\n  group 2"),
                "{}",
                o.text
            );
            assert!(o.text.contains(&format!("  {why}")), "{why}\n{}", o.text);
            assert_eq!(o.text.lines().count(), 2, "{}", o.text);
            assert_eq!(o.json["written"], false);
            assert_eq!(o.json["refused"].as_array().unwrap().len(), 1);
            assert_eq!(o.json["refused"][0]["group"], 2);
            assert!(o.json["records"].as_array().unwrap().is_empty());
        }

        // Two bad groups, one with two faults: all three are listed, with
        // the keys that were ignored.
        let o = run_plan(json!({"groups": [
            {"id": "cups", "files": ["art/cup.png", "art/hero.png", "art/spare.png"],
             "why": "hand", "sure": true},
            good("skies", "art/sky.png"),
            good("hills", "art/cup.png"),
        ]}));
        assert_eq!(o.exit, 1);
        assert_eq!(
            o.text,
            "2 of 3 groups refused; nothing was written:\n  \
             group 1 (cups): art/hero.png is a pose's picture: its record is the pose's (gp theme pose show), and it is never adopted\n  \
             group 1 (cups): art/spare.png: art.txt draws no such file, so it is no picture of the theme to adopt\n  \
             group 3 (hills): art/cup.png is in group 1 too\n\
             ignored keys of the plan's groups: sure\n"
        );

        // A file that is no plan at all is an error, and so is one that
        // is not there.
        for (text, why) in [
            ("{\"records\": []}", "a plan is a list of groups"),
            ("[]", "the plan has no group"),
            ("groups", "not JSON"),
        ] {
            fs::write(&plan, text).unwrap();
            let e = run(&plan_cmd(&theme, &src, &plan, true), &p)
                .err()
                .unwrap()
                .to_string();
            assert!(e.contains(why), "{e}");
            fs::remove_file(&plan).unwrap();
        }
        assert!(run(&plan_cmd(&theme, &src, &plan, true), &p).is_err());
        assert_eq!(files_under(d.path()), before);
    }

    /// --class and --note on the plain form are the record's class and
    /// note, on each record it writes; without them a record has neither,
    /// as before. --plan goes with none of the arguments it replaces.
    #[test]
    fn class_and_note_are_written_to_the_record_and_a_plan_goes_with_no_file_or_id() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up_for_a_plan(d.path());
        let cmd = |files: &[&str], id: Option<&str>, class, note: Option<&str>| ElementCmd::Adopt {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            files: files.iter().map(|f| (*f).to_owned()).collect(),
            id: id.map(str::to_owned),
            why: Some(WhyArg::Hand),
            made_by: None,
            class,
            note: note.map(str::to_owned),
            all_unrecorded: false,
            plan: None,
            write: true,
            src: Some(src.clone()),
            theme_dir: Some(theme.clone()),
        };
        run(
            &cmd(
                &["art/brick.png", "art/tile.png"],
                Some("tiles"),
                Some(ClassArg::Block),
                Some(" Laid in rows. "),
            ),
            &p,
        )
        .unwrap();
        let tiles = element::read(&src, "tiles").unwrap();
        assert_eq!(tiles.class, Some(element::Class::Block));
        assert_eq!(tiles.note, "Laid in rows.");
        assert_eq!(tiles.outputs.len(), 2);
        let text = fs::read_to_string(src.join("elements/tiles.toml")).unwrap();
        assert!(
            text.starts_with(
                "format = \"gp-element 1\"\nid = \"tiles\"\nnote = \"Laid in rows.\"\nclass = \"block\"\n"
            ),
            "{text}"
        );
        // One record a file, each with the class and the note.
        run(
            &cmd(
                &["art/sky.png", "art/hill.png"],
                None,
                Some(ClassArg::Item),
                Some("Far off."),
            ),
            &p,
        )
        .unwrap();
        for id in ["sky", "hill"] {
            let r = element::read(&src, id).unwrap();
            assert_eq!(r.class, Some(element::Class::Item), "{id}");
            assert_eq!(r.note, "Far off.", "{id}");
        }
        // Neither given: neither written.
        run(&cmd(&["art/cup.png"], None, None, None), &p).unwrap();
        let text = fs::read_to_string(src.join("elements/cup.toml")).unwrap();
        assert!(!text.contains("class") && !text.contains("note"), "{text}");
        // Check reads the record with its class and note as any other.
        let c = run(&check(&theme, &src, Some("tiles"), true), &p).unwrap();
        assert_eq!(c.json["counts"]["adopted"], 2);

        let base = ["gp", "theme", "element", "adopt", "mosshop", "hilltop"];
        let with = |more: &[&str]| crate::steps::parse(base.iter().chain(more));
        assert!(with(&["--plan", "plan.json"]).is_ok());
        assert!(with(&["--plan", "plan.json", "--write", "--src", "s"]).is_ok());
        assert!(with(&["art/cup.png", "--class", "item", "--note", "A cup."]).is_ok());
        assert!(with(&["art/cup.png", "--class", "prop"]).is_err());
        for more in [
            &["art/cup.png"][..],
            &["--id", "cups"],
            &["--all-unrecorded"],
            &["--why", "hand"],
            &["--made-by", "a brush"],
            &["--class", "item"],
            &["--note", "A cup."],
        ] {
            let mut v = vec!["--plan", "plan.json"];
            v.extend(more);
            assert!(with(&v).is_err(), "{more:?}");
        }
    }

    fn keep_cmd(
        theme: &Path,
        src: &Path,
        ids: &[&str],
        why: Option<&str>,
        plan: Option<&Path>,
        write: bool,
    ) -> ElementCmd {
        ElementCmd::Keep {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            ids: ids.iter().map(|i| (*i).to_owned()).collect(),
            why: why.map(str::to_owned),
            by: None,
            at: Some("2026-12-02".into()),
            plan: plan.map(Path::to_owned),
            write,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    /// The files under `d` whose bytes are not `before`'s, or that are new.
    fn changed_under(d: &Path, before: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<PathBuf> {
        files_under(d)
            .into_iter()
            .filter(|(k, v)| before.get(k) != Some(v))
            .map(|(k, _)| k)
            .collect()
    }

    /// GitHub issue 101, kept as shipped (the owner 2026-12-02: a picture
    /// may be kept as it ships and counted, not remade). keep lists
    /// without --write and writes nothing; with it the record's file is
    /// what it was with a `[kept]` table after it, and no other file is
    /// new or changed; check then says the decision on the picture's
    /// line. Refused, with nothing written for any element of the call:
    /// a record gp makes again, a picture changed since its record, an
    /// element with no record, an id given twice, one kept already, and
    /// a day that is none. --by and today's date are written when given
    /// and left out.
    #[test]
    fn keep_lists_without_write_then_writes_the_kept_table_and_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        let why = "The wall stays as it ships.";
        let before = files_under(d.path());
        let record = element::record_path(&src, "wall");
        let was = fs::read_to_string(&record).unwrap();

        let o = run(
            &keep_cmd(&theme, &src, &["wall"], Some(why), None, false),
            &p,
        )
        .unwrap();
        assert_eq!(o.exit, 0);
        assert_eq!(
            o.text,
            "would mark wall: 1 picture kept as shipped, by owner on 2026-12-02: The wall stays as it ships.\n\
             1 record of 1 picture would be marked kept as shipped by decision; nothing was written: give --write\n"
        );
        assert_eq!(o.json["written"], false);
        assert_eq!(
            o.json["records"],
            json!([{
                "id": "wall",
                "record": record,
                "files": ["art/wall.png"],
                "kept": {"by": "owner", "at": "2026-12-02", "why": why},
            }])
        );
        assert_eq!(files_under(d.path()), before);

        // Five that can't be kept beside one that can: nothing is written.
        let ids = ["wall", "lamp", "rug", "ghost", "door", "door"];
        let o = run(&keep_cmd(&theme, &src, &ids, Some(why), None, true), &p).unwrap();
        assert_eq!(o.exit, 1);
        let rug = element::read(&src, "rug").unwrap().outputs[0]
            .sha256
            .clone();
        let rug_now = element::sha_of(&fs::read(theme.join("art/rug.png")).unwrap());
        assert_eq!(
            o.text,
            format!(
                "5 of 6 elements refused; nothing was written:\n\
                 \x20 lamp: its source is drawn, which gp makes again: only an adopted record is kept as shipped (its record is {})\n\
                 \x20 rug: art/rug.png is not the picture its record names (recorded {}, the file is {}): it is adopted and changed, and a changed picture is not kept. Put the file back, or adopt it again as it is now\n\
                 \x20 ghost: element ghost has no record ({} is not there): only an adopted record is kept as shipped, and gp theme element adopt writes one\n\
                 \x20 door: its source is derived, which gp makes again: only an adopted record is kept as shipped (its record is {})\n\
                 \x20 door: the id door is given twice: it is argument 5's too\n",
                element::record_path(&src, "lamp").display(),
                short(&rug),
                short(&rug_now),
                element::record_path(&src, "ghost").display(),
                element::record_path(&src, "door").display(),
            )
        );
        assert_eq!(o.json["written"], false);
        assert_eq!(o.json["refused"].as_array().unwrap().len(), 5);
        assert_eq!(files_under(d.path()), before);
        // A day that is none, and no reason at all.
        let mut bad_day = keep_cmd(&theme, &src, &["wall"], Some(why), None, true);
        if let ElementCmd::Keep { at, .. } = &mut bad_day {
            *at = Some("tomorrow".into());
        }
        let o = run(&bad_day, &p).unwrap();
        assert_eq!(o.exit, 1);
        assert!(
            o.text.contains(
                "  wall: kept.at is \"tomorrow\", not a day as YYYY-MM-DD (its record is "
            ),
            "{}",
            o.text
        );
        let e = run(&keep_cmd(&theme, &src, &["wall"], None, None, true), &p)
            .err()
            .unwrap();
        assert_eq!(e.to_string(), "say why it is kept as shipped: --why TEXT");
        let o = run(
            &keep_cmd(&theme, &src, &["wall"], Some("  "), None, true),
            &p,
        )
        .unwrap();
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("  wall: kept.why is empty"), "{}", o.text);
        assert!(run(&keep_cmd(&theme, &src, &[], Some(why), None, true), &p).is_err());
        assert_eq!(files_under(d.path()), before);

        // Written: the one record, with the table after what it was.
        let w = run(
            &keep_cmd(&theme, &src, &["wall"], Some(why), None, true),
            &p,
        )
        .unwrap();
        assert_eq!(w.exit, 0);
        assert_eq!(
            w.text,
            "marked wall: 1 picture kept as shipped, by owner on 2026-12-02: The wall stays as it ships.\n\
             1 record of 1 picture marked kept as shipped by decision: the [kept] table was added to each record, and nothing else was written\n"
        );
        assert_eq!(w.json["written"], true);
        assert_eq!(
            changed_under(d.path(), &before),
            std::slice::from_ref(&record)
        );
        assert_eq!(
            fs::read_to_string(&record).unwrap(),
            format!(
                "{was}\n[kept]\nby = \"owner\"\nat = \"2026-12-02\"\nwhy = \"The wall stays as it ships.\"\n"
            )
        );
        let r = element::read(&src, "wall").unwrap();
        assert_eq!(element::problems(&r), Vec::<String>::new());
        assert_eq!(r.kept.as_ref().map(|k| k.by.as_str()), Some("owner"));
        // gp's own writer gives the same file.
        assert_eq!(
            element::to_text(&r).unwrap(),
            fs::read_to_string(&record).unwrap()
        );
        // check: adopted still, and the line says the decision.
        let c = run(&check(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/wall.png"), "adopted");
        assert!(
            c.text.contains(
                "  art/wall.png  element wall: kept as shipped by decision, by owner on 2026-12-02: The wall stays as it ships.\n"
            ),
            "{}",
            c.text
        );
        // Kept already.
        let after = files_under(d.path());
        let o = run(
            &keep_cmd(&theme, &src, &["wall"], Some("Again."), None, true),
            &p,
        )
        .unwrap();
        assert_eq!(o.exit, 1);
        assert_eq!(
            o.text,
            format!(
                "1 of 1 element refused; nothing was written:\n\
                 \x20 wall: it is kept as shipped already, by owner on 2026-12-02: The wall stays as it ships. (its record is {})\n",
                record.display()
            )
        );
        assert_eq!(files_under(d.path()), after);

        // --by, and with no --at today's date.
        run(
            &adopt_cmd(&theme, &src, &["art/cup.png"], None, false, true),
            &p,
        )
        .unwrap();
        let o = run(
            &ElementCmd::Keep {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                ids: vec!["cup".into()],
                why: Some(" It is a cup. ".into()),
                by: Some("lead".into()),
                at: None,
                plan: None,
                write: true,
                src: Some(src.clone()),
                theme_dir: Some(theme.clone()),
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let k = element::read(&src, "cup").unwrap().kept.unwrap();
        assert_eq!((k.by.as_str(), k.why.as_str()), ("lead", "It is a cup."));
        assert!(element::date_ok(&k.at), "{}", k.at);
        assert_eq!(k.at, today());
    }

    /// keep --plan takes the groups file adopt --plan took: with --why it
    /// marks each group's record, the keys it does not read named once,
    /// and without --why such a plan is refused, since its `why` words
    /// say what made the pictures. A plan of its own says why, by whom
    /// and when for each group. Every group is checked before any record
    /// is written, and a refused group leaves every file as it was.
    #[test]
    fn keep_by_a_plan_marks_each_groups_record_and_a_refused_group_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up_for_a_plan(d.path());
        let plan = d.path().join("plan.json");
        fs::write(
            &plan,
            json!({"theme": "hilltop", "groups": [
                {"id": "cups", "files": ["art/cup.png"], "why": "hand", "class": "item",
                 "note": "The cup on the shelf.", "sure": true},
                {"id": "skies", "files": ["art/sky.png", "art/hill.png"], "why": "lost"},
                {"id": "tiles", "files": ["art/brick.png", "art/tile.png"], "why": "script",
                 "made_by": "scripts/props.py", "class": "block"},
            ]})
            .to_string(),
        )
        .unwrap();
        let o = run(&plan_cmd(&theme, &src, &plan, true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let before = files_under(d.path());
        let why = "The owner on 2026-12-02: kept as it ships, and counted.";

        // The adopt plan with no --why: its words are not reasons to keep.
        let o = run(&keep_cmd(&theme, &src, &[], None, Some(&plan), true), &p).unwrap();
        assert_eq!(o.exit, 1);
        let said = |w: &str| {
            format!(
                "its `why` is {w:?}, an adopt plan's word for what made the picture: say why it is kept as shipped, in the group or with --why TEXT for every group"
            )
        };
        assert_eq!(
            o.text,
            format!(
                "3 of 3 groups refused; nothing was written:\n\
                 \x20 group 1 (cups): {}\n\
                 \x20 group 2 (skies): {}\n\
                 \x20 group 3 (tiles): {}\n\
                 ignored keys of the plan's groups: class, files, made_by, note, sure\n",
                said("hand"),
                said("lost"),
                said("script")
            )
        );
        assert_eq!(files_under(d.path()), before);

        // With --why: listed, then written, three records and no other file.
        let o = run(
            &keep_cmd(&theme, &src, &[], Some(why), Some(&plan), false),
            &p,
        )
        .unwrap();
        assert_eq!(o.exit, 0);
        assert_eq!(
            o.text,
            format!(
                "would mark cups: 1 picture kept as shipped, by owner on 2026-12-02: {why}\n\
                 would mark skies: 2 pictures kept as shipped, by owner on 2026-12-02: {why}\n\
                 would mark tiles: 2 pictures kept as shipped, by owner on 2026-12-02: {why}\n\
                 3 records of 5 pictures would be marked kept as shipped by decision; nothing was written: give --write\n\
                 ignored keys of the plan's groups: class, files, made_by, note, sure\n"
            )
        );
        assert_eq!(
            o.json["ignored_keys"],
            json!(["class", "files", "made_by", "note", "sure"])
        );
        assert_eq!(files_under(d.path()), before);
        let w = run(
            &keep_cmd(&theme, &src, &[], Some(why), Some(&plan), true),
            &p,
        )
        .unwrap();
        assert_eq!(w.exit, 0);
        assert_eq!(
            w.text,
            o.text.replace("would mark ", "marked ").replace(
                "would be marked kept as shipped by decision; nothing was written: give --write",
                "marked kept as shipped by decision: the [kept] table was added to each record, and nothing else was written"
            )
        );
        assert_eq!(w.json["records"], o.json["records"]);
        let records = ["cups", "skies", "tiles"].map(|id| element::record_path(&src, id));
        assert_eq!(changed_under(d.path(), &before), records);
        for f in &records {
            assert_eq!(
                String::from_utf8(fs::read(f).unwrap()).unwrap(),
                format!(
                    "{}\n[kept]\nby = \"owner\"\nat = \"2026-12-02\"\nwhy = \"{why}\"\n",
                    String::from_utf8(before[f].clone()).unwrap()
                )
            );
        }
        // The class and note adopt wrote are as they were.
        let cups = element::read(&src, "cups").unwrap();
        assert_eq!(cups.class, Some(element::Class::Item));
        assert_eq!(cups.note, "The cup on the shelf.");

        // A plan of its own, with six groups that can't be kept.
        let own = d.path().join("keep.json");
        let good = json!({"id": "wall", "why": "It reads well.", "by": "lead", "at": "2026-11-30"});
        fs::write(
            &own,
            json!([
                good,
                {"id": "rug", "why": "It is soft."},
                {"id": "wall", "why": "Again."},
                "x",
                {"why": "No id."},
                {"id": "lamp", "why": 7},
                {"id": "skies"},
            ])
            .to_string(),
        )
        .unwrap();
        let after = files_under(d.path());
        let mut cmd = keep_cmd(&theme, &src, &[], None, Some(&own), true);
        if let ElementCmd::Keep { at, .. } = &mut cmd {
            *at = None;
        }
        let o = run(&cmd, &p).unwrap();
        assert_eq!(o.exit, 1);
        let lines: Vec<&str> = o.text.lines().collect();
        assert_eq!(lines.len(), 7, "{}", o.text);
        assert_eq!(lines[0], "6 of 7 groups refused; nothing was written:");
        assert!(
            lines[1].starts_with(
                "  group 2 (rug): art/rug.png is not the picture its record names (recorded "
            ),
            "{}",
            o.text
        );
        assert_eq!(
            lines[2..],
            [
                "  group 3 (wall): the id wall is given twice: it is group 1's too",
                "  group 4: it is \"x\", not a group",
                "  group 5: it has no `id`",
                "  group 6 (lamp): its `why` is 7, not words",
                "  group 7 (skies): it has no `why`, and no --why TEXT says why for every group",
            ]
        );
        assert_eq!(files_under(d.path()), after);
        // The one good group alone: its own by and day.
        fs::write(&own, json!({"groups": [good]}).to_string()).unwrap();
        let after = files_under(d.path());
        let o = run(&cmd, &p).unwrap();
        assert_eq!(
            o.text,
            "marked wall: 1 picture kept as shipped, by lead on 2026-11-30: It reads well.\n\
             1 record of 1 picture marked kept as shipped by decision: the [kept] table was added to each record, and nothing else was written\n"
        );
        assert_eq!(
            changed_under(d.path(), &after),
            [element::record_path(&src, "wall")]
        );
        assert!(
            fs::read_to_string(element::record_path(&src, "wall"))
                .unwrap()
                .ends_with(
                    "\n[kept]\nby = \"lead\"\nat = \"2026-11-30\"\nwhy = \"It reads well.\"\n"
                )
        );
        // An argument holds for every group in place of its own.
        fs::remove_file(element::record_path(&src, "wall")).unwrap();
        fs::write(
            element::record_path(&src, "wall"),
            &after[&element::record_path(&src, "wall")],
        )
        .unwrap();
        let o = run(
            &keep_cmd(&theme, &src, &[], Some("All of them."), Some(&own), false),
            &p,
        )
        .unwrap();
        assert!(
            o.text.starts_with(
                "would mark wall: 1 picture kept as shipped, by lead on 2026-12-02: All of them.\n"
            ),
            "{}",
            o.text
        );
        // No plan at all.
        for text in ["[]", "{\"groups\": 3}", "not json"] {
            fs::write(&own, text).unwrap();
            assert!(run(&cmd, &p).is_err(), "{text}");
        }
        fs::remove_file(&own).unwrap();
        assert!(run(&cmd, &p).is_err());
    }

    /// keep's arguments as clap takes them: ids with --why, --by and --at,
    /// a plan with and without --why, and never a plan beside an id.
    #[test]
    fn keep_takes_ids_or_a_plan_and_never_both() {
        let base = ["gp", "theme", "element", "keep", "mosshop", "hilltop"];
        let with = |more: &[&str]| crate::steps::parse(base.iter().chain(more));
        assert!(with(&["wall", "rug", "--why", "They stay.", "--write"]).is_ok());
        assert!(with(&["wall", "--why", "x", "--by", "lead", "--at", "2026-12-02"]).is_ok());
        assert!(with(&["--plan", "plan.json", "--why", "x", "--write"]).is_ok());
        assert!(with(&["--plan", "plan.json"]).is_ok());
        assert!(with(&["wall", "--plan", "plan.json"]).is_err());
    }

    /// The made-from.txt reader the fit and this check share: a pose's
    /// picture is one fitted from a cell, and a fit's held copy of its
    /// part under another name; a plain `placed` picture is not.
    #[test]
    fn a_poses_pictures_are_the_cells_and_their_held_copies() {
        let art = "gp-art 1\nscale 4\n\
            pic frame-0-0.png art/hero.png 16 16 0 0\n\
            pic frame-1-0.png art/cup.png 16 16 0 0\n\
            pic frame-2-0.png art/shelf-cup.png 16 16 0 0\n\
            #+ with frame-0-0.png pic frame-2-0.png art/hero-cup.png 16 16 0 0\n\
            pic frame-3-0.png art/lamp.png 16 16 0 0\n";
        let rules = ArtRules::read(art).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        let made = "gp-made-from 1\nsheets sheets.json\nfit model frame-0-0.png\ncell sheet-01 R01 frame-0-0.png frame-1-0.png\nplaced frame-2-0.png with frame-0-0.png\nplaced frame-3-0.png\nnot placed frame-9-0.png (not frame-0-0.png's figure)\nmade-with gp\n";
        let lines = made_lines(made);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(
            lines[1],
            crate::theme_fit_large::MadeLine {
                kind: MadeKind::PlacedWith(vec!["frame-0-0.png".into()]),
                names: vec!["frame-2-0.png".into()],
            }
        );
        let files: Vec<String> = pose_files(&rules, made).into_iter().collect();
        assert_eq!(files, ["art/cup.png", "art/hero-cup.png", "art/hero.png"]);
    }

    /// `check` that runs the records, their script steps too.
    fn check_built(theme: &Path, src: &Path, only: Option<&str>, strict: bool) -> ElementCmd {
        check_scripts(theme, src, only, strict, true)
    }

    fn check_scripts(
        theme: &Path,
        src: &Path,
        only: Option<&str>,
        strict: bool,
        run_scripts: bool,
    ) -> ElementCmd {
        ElementCmd::Check {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            only: only.map(str::to_owned),
            strict,
            records: false,
            no_build: false,
            run_scripts,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    /// `build` that runs the records' script steps too.
    fn build_cmd(theme: &Path, src: &Path, ids: &[&str], write: bool) -> ElementCmd {
        build_scripts(theme, src, ids, write, true)
    }

    fn build_scripts(
        theme: &Path,
        src: &Path,
        ids: &[&str],
        write: bool,
        run_scripts: bool,
    ) -> ElementCmd {
        ElementCmd::Build {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            ids: ids.iter().map(|i| (*i).to_owned()).collect(),
            write,
            run_scripts,
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    /// A record with no scene, note or approval.
    fn record(id: &str, source: Source, steps: Vec<Step>, outputs: Vec<element::Output>) -> Record {
        Record {
            id: id.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source,
            steps,
            outputs,
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        }
    }

    /// An output whose record was never built: no hash, no size.
    fn unbuilt(file: &str, from: &str, feed: &str) -> element::Output {
        element::Output {
            file: file.to_owned(),
            from: from.to_owned(),
            size: [1, 1],
            sha256: ZEROS.to_owned(),
            feeds: vec![feed.to_owned()],
        }
    }

    fn input(name: &str, from: &str) -> element::Input {
        element::Input {
            name: name.to_owned(),
            sha256: element::UNKNOWN.to_owned(),
            from: from.to_owned(),
        }
    }

    fn sha_of_file(p: &Path) -> String {
        element::sha_of(&fs::read(p).unwrap())
    }

    /// A made-up theme whose every picture but the pose's and one adopted
    /// base is made by a record, none of them built yet (no hash in any
    /// record, and of the made pictures only the adopted base is there):
    ///
    /// - art/hero.png: a pose's.
    /// - art/plank.png: adopted, 4 by 2, each pixel its own colour.
    /// - art/swatch.png (element swatch): drawn, one fill, a stage piece.
    /// - art/plank-left.png (plank-left): derived, the plank mirrored.
    /// - art/floor.png (floor): derived, the plank tiled to 8 by 2 with
    ///   every other copy mirrored.
    /// - art/stamp.png (stamp): a script copies the plank, then a flip.
    fn unbuilt_theme(d: &Path) -> (PathBuf, PathBuf) {
        let (theme, src) = (d.join("theme"), d.join("src"));
        png(&theme.join("art/hero.png"), 4, 4, [1, 2, 3, 255]);
        let mut plank = Rgba::new(4, 2);
        for (i, p) in plank.pixels.iter_mut().enumerate() {
            *p = [i as u8 * 30, 200 - i as u8 * 20, 40, 255];
        }
        fs::write(theme.join("art/plank.png"), plank.png()).unwrap();
        fs::write(
            theme.join("art.txt"),
            "gp-art 1\nscale 4\n\
             stage 2 40 30 60 20 16 30\n\
             stage_piece sw art/swatch.png 1 1\n\
             pic frame-0-0.png art/hero.png 16 16 0 0\n\
             pic frame-1-0.png art/plank.png 16 16 0 0\n\
             pic frame-2-0.png art/plank-left.png 16 16 0 0\n\
             pic frame-3-0.png art/floor.png 16 16 0 0\n\
             pic frame-4-0.png art/stamp.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(
            theme.join(MADE_FROM),
            "gp-made-from 1\nsheets sheets.json\ncell sheet-01 R01 frame-0-0.png\n",
        )
        .unwrap();
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(
            src.join("scripts/stamp.sh"),
            "cp \"$GP_ELEMENT_IN/plank.png\" made.png\n",
        )
        .unwrap();
        let from_plank = || {
            Source::Derived(element::Derived {
                inputs: vec![input("plank", "theme:art/plank.png")],
            })
        };
        let flip = |on: &str, name: &str| Step::Flip {
            on: on.to_owned(),
            name: name.to_owned(),
            across: element::Across::X,
        };
        let records = [
            record(
                "plank",
                Source::Adopted(element::Adopted {
                    why: element::Why::Hand,
                    made_by: String::new(),
                    script_sha256: String::new(),
                    near: None,
                }),
                Vec::new(),
                vec![element::Output {
                    file: "art/plank.png".into(),
                    from: element::SHIPPED.into(),
                    size: [4, 2],
                    sha256: sha_of_file(&theme.join("art/plank.png")),
                    feeds: vec!["pic frame-1-0.png".into()],
                }],
            ),
            record(
                "swatch",
                Source::Drawn(element::Drawn {
                    canvas: [6, 4],
                    draw: vec![element::Shape::Fill {
                        color: "3a2a5a".into(),
                    }],
                }),
                Vec::new(),
                vec![unbuilt("art/swatch.png", element::SOURCE, "stage_piece sw")],
            ),
            record(
                "plank-left",
                from_plank(),
                vec![flip("", "left")],
                vec![unbuilt("art/plank-left.png", "left", "pic frame-2-0.png")],
            ),
            record(
                "floor",
                from_plank(),
                vec![Step::Tile {
                    on: "plank".into(),
                    name: "run".into(),
                    size: [8, 2],
                    mirror: true,
                }],
                vec![unbuilt("art/floor.png", "run", "pic frame-3-0.png")],
            ),
            record(
                "stamp",
                Source::Derived(element::Derived { inputs: Vec::new() }),
                vec![
                    Step::Script {
                        run: vec!["/bin/sh".into(), "scripts/stamp.sh".into()],
                        script_sha256: element::UNKNOWN.into(),
                        timeout_s: None,
                        env: BTreeMap::new(),
                        inputs: vec![element::ScriptInput {
                            name: "plank.png".into(),
                            from: "theme:art/plank.png".into(),
                            sha256: element::UNKNOWN.into(),
                        }],
                        outputs: vec![element::ScriptOutput {
                            name: "copied".into(),
                            file: "made.png".into(),
                        }],
                    },
                    // The step after a script takes its first output.
                    flip("", "stamped"),
                ],
                vec![unbuilt("art/stamp.png", "stamped", "pic frame-4-0.png")],
            ),
        ];
        for r in records {
            assert_eq!(element::problems(&r), Vec::<String>::new(), "{}", r.id);
            element::write(&src, &r).unwrap();
        }
        (theme, src)
    }

    /// The same theme with every record built and written.
    fn built_theme(d: &Path) -> (PathBuf, PathBuf) {
        let (theme, src) = unbuilt_theme(d);
        let o = run(&build_cmd(&theme, &src, &[], true), &paths(d)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        (theme, src)
    }

    /// GitHub issue 101, landing 2: no script is run unless --run-scripts
    /// is given. The made-up theme's script writes a marker file outside
    /// its folder, at an absolute path its step's env gives it, so the
    /// marker tells whether a process was started. Without the flag check
    /// classes the script's picture by its record's hash and says the
    /// script was not run, with the flag's name, the script's path and
    /// its sha256, and still names a script and a declared input whose
    /// bytes changed; build skips the record and --write writes nothing
    /// for it. With the flag both run it.
    #[test]
    fn a_script_is_run_only_with_run_scripts() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = unbuilt_theme(d.path());
        let mark = d.path().join("ran.txt");
        let script = src.join("scripts/stamp.sh");
        fs::write(
            &script,
            "cp \"$GP_ELEMENT_IN/plank.png\" made.png\necho ran > \"$MARK\"\n",
        )
        .unwrap();
        let mut stamp = element::read(&src, "stamp").unwrap();
        let Step::Script { env, .. } = &mut stamp.steps[0] else {
            panic!("stamp's first step is its script");
        };
        env.insert("MARK".into(), mark.to_string_lossy().into_owned());
        element::write(&src, &stamp).unwrap();
        let ran = |what: &str, want: bool| {
            assert_eq!(mark.exists(), want, "{what}");
            let _ = fs::remove_file(&mark);
        };

        // Nothing built yet: without the flag, build skips the record
        // and, with --write, writes neither its picture nor its record.
        let record_was = fs::read(element::record_path(&src, "stamp")).unwrap();
        for write in [false, true] {
            let o = run(&build_scripts(&theme, &src, &["stamp"], write, false), &p).unwrap();
            ran("build without the flag", false);
            assert_eq!(o.exit, 0, "{}", o.text);
            let sha = sha_of_file(&script);
            assert_eq!(
                o.text,
                format!(
                    "stamp: skipped (it has a script step, and a script is run only with --run-scripts)\n    stamp: step 1 runs scripts/stamp.sh (sha256 {sha})\n0 outputs equal, 0 differ; 1 record skipped; {}\n",
                    if write {
                        "written"
                    } else {
                        "nothing was written: give --write"
                    }
                )
            );
            assert_eq!(o.json["scripts_run"], false);
            assert_eq!(o.json["elements"][0]["script_not_run"], true);
            assert_eq!(o.json["scripts"][0]["script"], "scripts/stamp.sh");
            assert_eq!(o.json["scripts"][0]["sha256"], json!(sha));
            assert_eq!(
                o.json["scripts"][0]["says"],
                json!(format!(
                    "runs the script scripts/stamp.sh (sha256 {sha}) of element stamp, step 1, as `/bin/sh scripts/stamp.sh`"
                ))
            );
            assert!(!theme.join("art/stamp.png").exists(), "{write}");
            assert_eq!(
                fs::read(element::record_path(&src, "stamp")).unwrap(),
                record_was
            );
        }
        // The whole theme without the flag: the closed records are built
        // and written, the script's is not.
        let o = run(&build_scripts(&theme, &src, &[], true, false), &p).unwrap();
        ran("build of every record without the flag", false);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(theme.join("art/floor.png").exists());
        assert!(!theme.join("art/stamp.png").exists());

        // With the flag the script runs and its picture is written.
        let o = run(&build_scripts(&theme, &src, &["stamp"], true, true), &p).unwrap();
        ran("build with the flag", true);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["scripts_run"], true);
        assert_eq!(o.json["scripts"], json!([]));
        assert!(theme.join("art/stamp.png").exists());

        // check without the flag: recorded by its hash, the script named
        // and not run, and --strict passes as it did before records ran.
        let sha = sha_of_file(&script);
        let o = run(&check_scripts(&theme, &src, None, true, false), &p).unwrap();
        ran("check without the flag", false);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(class_of(&o, "art/stamp.png"), "recorded");
        assert_eq!(class_of(&o, "art/floor.png"), "recipe");
        assert_eq!(o.json["rebuild_checked"], true);
        assert_eq!(o.json["scripts_run"], false);
        assert_eq!(o.json["scripts"][0]["sha256"], json!(sha));
        assert!(
            o.text.contains(
                "recorded (the record's hash is the file's; its record was not run: it could not be built, or it has a script step, see below):\n  art/stamp.png  element stamp: its script was not run (--run-scripts runs it)\n"
            ),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(&format!(
                "scripts not run (gp theme element check --run-scripts runs them, each in a folder of its own):\n  stamp: step 1 runs scripts/stamp.sh (sha256 {sha})\n"
            )),
            "{}",
            o.text
        );
        assert!(
            !o.text.contains("records with something wrong"),
            "{}",
            o.text
        );
        let one = run(&check_scripts(&theme, &src, Some("floor"), true, false), &p).unwrap();
        assert_eq!(one.json["scripts"], json!([]));
        assert!(!one.text.contains("scripts not run"), "{}", one.text);

        // A script and a declared input whose bytes changed are still
        // named, with nothing run.
        let mut edited = fs::read(&script).unwrap();
        edited.extend_from_slice(b"# a later edit\n");
        fs::write(&script, edited).unwrap();
        let plank_was = sha_of_file(&theme.join("art/plank.png"));
        png(&theme.join("art/plank.png"), 4, 2, [9, 9, 9, 255]);
        let o = run(&check_scripts(&theme, &src, None, false, false), &p).unwrap();
        ran("check of a changed script without the flag", false);
        assert_eq!(class_of(&o, "art/stamp.png"), "recorded");
        let since: Vec<&str> = o.json["changed_since_build"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| l.as_str())
            .filter(|l| l.starts_with("stamp: "))
            .collect();
        assert_eq!(
            since,
            [
                format!(
                    "stamp: the script scripts/stamp.sh (step 1) changed since the build: recorded {}, now {}",
                    short(&sha),
                    short(&sha_of_file(&script))
                ),
                format!(
                    "stamp: step 1's input plank.png (theme:art/plank.png) changed since the build: recorded {}, now {}",
                    short(&plank_was),
                    short(&sha_of_file(&theme.join("art/plank.png")))
                ),
            ]
        );
        let b = run(&build_scripts(&theme, &src, &["stamp"], false, false), &p).unwrap();
        ran("build of a changed script without the flag", false);
        assert!(
            b.text
                .contains("    the script scripts/stamp.sh (step 1) changed since the build: "),
            "{}",
            b.text
        );

        // With the flag check runs it: the changed plank gives other
        // pixels than the file's.
        let o = run(&check_scripts(&theme, &src, None, false, true), &p).unwrap();
        ran("check with the flag", true);
        assert_eq!(o.json["scripts_run"], true);
        assert_eq!(o.json["scripts"], json!([]));
        assert_eq!(class_of(&o, "art/stamp.png"), "differs");
        assert!(!o.text.contains("scripts not run"), "{}", o.text);

        // --no-build runs nothing either, and names no script.
        let o = run(&check(&theme, &src, None, false), &p).unwrap();
        ran("check --no-build", false);
        assert_eq!(o.json["scripts"], json!([]));
    }

    /// GitHub issue 101, landing 2: build runs each record and, without
    /// --write, only says how each output compares with the theme's file;
    /// with it, it writes the files that differ and sets each output's
    /// sha256 and size, each input's and script's sha256, and the
    /// stage_piece line's size. A script step's output is used by the
    /// step after it. A second build finds every output equal and writes
    /// nothing.
    #[test]
    fn build_lists_then_writes_the_files_and_sets_the_output_hashes() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = unbuilt_theme(d.path());
        let plank = Rgba::load(&theme.join("art/plank.png")).unwrap();
        // A file with the right pixels from another encoder's bytes is
        // left as it is: here the floor, written with other bytes than
        // gp's own PNG of it would be.
        let floor = theme_ops::tile(&plank, [8, 2], true);
        let mut other_bytes = floor.png();
        other_bytes.extend_from_slice(b"trailing bytes a PNG reader passes over");
        fs::write(theme.join("art/floor.png"), &other_bytes).unwrap();
        assert_eq!(Rgba::from_png(&other_bytes).unwrap(), floor);

        let before = crate::theme_look::files_under(d.path());
        let stamp_was = fs::read(element::record_path(&src, "stamp")).unwrap();
        let o = run(&build_cmd(&theme, &src, &[], false), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["written"], false);
        for line in [
            "plank: skipped (adopted: gp can't make it again)\n",
            "floor: art/floor.png equal\n",
            "plank-left: art/plank-left.png differs: 8 pixels differ (100%), mean 132.5 a channel; the file is not there\n",
            "stamp: art/stamp.png differs: 8 pixels differ (100%), mean 132.5 a channel; the file is not there\n",
            "swatch: art/swatch.png differs: 24 pixels differ (100%), mean 111.25 a channel; the file is not there; art.txt's line would be `stage_piece sw art/swatch.png 6 4`\n",
            "1 output equal, 3 differ; 1 record skipped; nothing was written: give --write\n",
        ] {
            assert!(o.text.contains(line), "{line}\n{}", o.text);
        }
        // Nothing was written: no file is new, and the records and
        // art.txt are as they were.
        assert_eq!(crate::theme_look::files_under(d.path()), before);
        assert_eq!(
            fs::read(element::record_path(&src, "stamp")).unwrap(),
            stamp_was
        );
        assert!(
            fs::read_to_string(theme.join("art.txt"))
                .unwrap()
                .contains("stage_piece sw art/swatch.png 1 1\n")
        );

        let o = run(&build_cmd(&theme, &src, &[], true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text
                .contains("1 output equal, 3 differ; 1 record skipped; written\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("; wrote it, 6x4 "), "{}", o.text);
        assert!(
            o.text
                .contains("; `stage_piece sw art/swatch.png 6 4` in art.txt\n"),
            "{}",
            o.text
        );
        // The pictures: the swatch one colour, the plank mirrored, and
        // the script's copy mirrored by the step after it.
        let swatch = Rgba::load(&theme.join("art/swatch.png")).unwrap();
        assert_eq!((swatch.width, swatch.height), (6, 4));
        assert!(swatch.pixels.iter().all(|c| *c == [0x3a, 0x2a, 0x5a, 255]));
        let left = theme_ops::flip(&plank);
        assert_eq!(Rgba::load(&theme.join("art/plank-left.png")).unwrap(), left);
        assert_eq!(Rgba::load(&theme.join("art/stamp.png")).unwrap(), left);
        // The equal file's bytes were left.
        assert_eq!(fs::read(theme.join("art/floor.png")).unwrap(), other_bytes);
        // Each record's outputs hold their files' hashes and sizes.
        for (id, file, size) in [
            ("swatch", "art/swatch.png", [6, 4]),
            ("plank-left", "art/plank-left.png", [4, 2]),
            ("floor", "art/floor.png", [8, 2]),
            ("stamp", "art/stamp.png", [4, 2]),
        ] {
            let r = element::read(&src, id).unwrap();
            assert_eq!(r.outputs[0].sha256, sha_of_file(&theme.join(file)), "{id}");
            assert_eq!(r.outputs[0].size, size, "{id}");
        }
        // The inputs' and the script's hashes as the build read them.
        let plank_sha = sha_of_file(&theme.join("art/plank.png"));
        let Source::Derived(dv) = element::read(&src, "floor").unwrap().source else {
            panic!("floor is derived");
        };
        assert_eq!(dv.inputs[0].sha256, plank_sha);
        let stamp = element::read(&src, "stamp").unwrap();
        let Step::Script {
            script_sha256,
            inputs,
            ..
        } = &stamp.steps[0]
        else {
            panic!("stamp's first step is its script");
        };
        assert_eq!(script_sha256, &sha_of_file(&src.join("scripts/stamp.sh")));
        assert_eq!(inputs[0].sha256, plank_sha);
        // The stage piece's line has the swatch's size, once.
        let art = fs::read_to_string(theme.join("art.txt")).unwrap();
        assert!(art.contains("stage_piece sw art/swatch.png 6 4\n"), "{art}");
        assert_eq!(art.matches("stage_piece sw").count(), 1, "{art}");

        // Built again: every output equal, no file and no record written.
        let files = |d: &Path| -> Vec<(String, Vec<u8>)> {
            crate::theme_look::files_under(d)
                .into_iter()
                .map(|f| (f.clone(), fs::read(d.join(&f)).unwrap()))
                .collect()
        };
        let was = files(d.path());
        let o = run(&build_cmd(&theme, &src, &[], true), &p).unwrap();
        assert!(
            o.text
                .contains("4 outputs equal, 0 differ; 1 record skipped; written\n"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("record written"), "{}", o.text);
        assert_eq!(files(d.path()), was);
        // One element by name; a name there is no record for is refused.
        let o = run(&build_cmd(&theme, &src, &["stamp"], false), &p).unwrap();
        assert_eq!(
            o.text,
            "stamp: art/stamp.png equal\n1 output equal, 0 differ; nothing was written: give --write\n"
        );
        assert!(run(&build_cmd(&theme, &src, &["gate"], false), &p).is_err());
    }

    /// GitHub issue 101, the drawn shapes: a made-up record of two rects
    /// one pixel wide, each half clear and one across the other, builds
    /// a file whose pixels and whose bytes are literals here, the pixel
    /// where they cross laid by gp's alpha rule; check then calls it a
    /// recipe. A box of no size is a problem check names by the shape's
    /// place, and a field no shape has is a record check can't read,
    /// named too; neither is built.
    #[test]
    fn a_drawing_of_two_thin_rects_with_alpha_builds_the_bytes_of_a_literal() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = unbuilt_theme(d.path());
        let thin = |at, color: &str| element::Shape::Rect {
            at,
            color: color.into(),
            outline: String::new(),
            outline_width: None,
        };
        let mut cross = element::read(&src, "swatch").unwrap();
        cross.source = Source::Drawn(element::Drawn {
            canvas: [4, 3],
            draw: vec![
                thin([1, 0, 1, 3], "ff000080"),
                thin([0, 1, 4, 1], "0000ff80"),
            ],
        });
        element::write(&src, &cross).unwrap();
        let text = fs::read_to_string(element::record_path(&src, "swatch")).unwrap();
        assert!(
            text.contains(
                "[source]\nkind = \"drawn\"\ncanvas = [4, 3]\n\n[[source.draw]]\nshape = \"rect\"\nat = [1, 0, 1, 3]\ncolor = \"ff000080\"\n\n[[source.draw]]\nshape = \"rect\"\nat = [0, 1, 4, 1]\ncolor = \"0000ff80\"\n\n[[output]]\n"
            ),
            "{text}"
        );
        let o = run(&build_cmd(&theme, &src, &["swatch"], true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let bytes = fs::read(theme.join("art/swatch.png")).unwrap();
        let (red, blue, none) = ([255, 0, 0, 128], [0, 0, 255, 128], [0u8; 4]);
        // Half blue over half red: three quarters solid, a third red.
        let both = [85, 0, 170, 192];
        let want = Rgba {
            width: 4,
            height: 3,
            pixels: vec![
                none, red, none, none, blue, both, blue, blue, none, red, none, none,
            ],
        };
        assert_eq!(Rgba::from_png(&bytes).unwrap(), want);
        assert_eq!(bytes, want.png());
        // The file itself, as this gp's PNG writer gives those pixels:
        // read off a first run, where the pixels above were worked out
        // by hand.
        assert_eq!(
            element::sha_of(&bytes),
            "eed8fa5b0570c7a2e1cc25ab5ffb83fbc86ffe6c2bc25a9fc41fa54910d3543c"
        );
        let r = element::read(&src, "swatch").unwrap();
        assert_eq!(r.outputs[0].sha256, element::sha_of(&bytes));
        assert_eq!(r.outputs[0].size, [4, 3]);
        let o = run(&check_built(&theme, &src, Some("swatch"), true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(class_of(&o, "art/swatch.png"), "recipe");
        // Built again on another day: the same bytes, nothing written.
        let o = run(&build_cmd(&theme, &src, &["swatch"], true), &p).unwrap();
        assert!(
            o.text.starts_with("swatch: art/swatch.png equal\n"),
            "{}",
            o.text
        );
        assert_eq!(fs::read(theme.join("art/swatch.png")).unwrap(), bytes);

        // A box of no size.
        let good = fs::read_to_string(element::record_path(&src, "swatch")).unwrap();
        let record = element::record_path(&src, "swatch");
        fs::write(
            &record,
            good.replace("at = [1, 0, 1, 3]", "at = [1, 0, 0, 3]"),
        )
        .unwrap();
        let o = run(&check_built(&theme, &src, Some("swatch"), true), &p).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("source.draw 1: its box has no width or height"),
            "{}",
            o.text
        );
        let b = run(&build_cmd(&theme, &src, &["swatch"], true), &p).unwrap();
        assert_eq!(b.exit, 1);
        assert!(
            b.text.starts_with(
                "swatch: not built: its record has something wrong: source.draw 1: its box has no width or height\n"
            ),
            "{}",
            b.text
        );
        // A field no shape has.
        fs::write(
            &record,
            good.replace("at = [1, 0, 1, 3]\n", "at = [1, 0, 1, 3]\nblur = 2\n"),
        )
        .unwrap();
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains("swatch.toml") && o.text.contains("blur"),
            "{}",
            o.text
        );
        assert_eq!(fs::read(theme.join("art/swatch.png")).unwrap(), bytes);
    }

    /// A rebuild equal to the file is a recipe; one changed pixel is a
    /// picture that differs, named with its count; --strict fails on it.
    #[test]
    fn a_rebuild_equal_to_the_file_is_a_recipe_and_a_changed_pixel_is_counted() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = built_theme(d.path());
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["rebuild_checked"], true);
        assert_eq!(
            o.text,
            "6 pictures art.txt draws: 1 pose; 4 recipe; 0 differs; 0 recorded; 0 changed; 1 adopted; 0 adopted, changed; 0 none\n\
             recipe (its record, run again, gives the file):\n\
             \x20 art/plank-left.png  element plank-left\n\
             \x20 art/floor.png  element floor\n\
             \x20 art/stamp.png  element stamp\n\
             \x20 art/swatch.png  element swatch\n\
             adopted (kept as it ships: gp can't make it again):\n\
             \x20 art/plank.png  element plank\n\
             proofs written (gp theme catalogue and gp progress read them, and run no script):\n\
             \x20 stamp: its scripts gave its 1 file, and elements/proved/stamp.jsonl keeps the proof\n"
        );
        // The run of the stamp's script left its proof, and the records
        // with no script step have none.
        let proofs: Vec<String> = fs::read_dir(crate::theme_proof::dir(&src))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(proofs, ["stamp.jsonl"]);
        for file in [
            "art/floor.png",
            "art/plank-left.png",
            "art/stamp.png",
            "art/swatch.png",
        ] {
            assert_eq!(class_of(&o, file), "recipe");
        }
        // With --no-build the same pictures are only recorded.
        let h = run(&check(&theme, &src, None, true), &p).unwrap();
        assert_eq!(h.json["rebuild_checked"], false);
        assert_eq!(class_of(&h, "art/floor.png"), "recorded");
        assert!(
            h.text.starts_with(
                "6 pictures art.txt draws: 1 pose; 4 recorded; 0 changed; 1 adopted; 0 adopted, changed; 0 none\n"
            ),
            "{}",
            h.text
        );

        // One pixel of the floor edited by hand: one channel, by 10.
        let mut floor = Rgba::load(&theme.join("art/floor.png")).unwrap();
        let was = floor.get(5, 1);
        floor.set(5, 1, [was[0], was[1], was[2] + 10, was[3]]);
        fs::write(theme.join("art/floor.png"), floor.png()).unwrap();
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 1);
        assert_eq!(class_of(&o, "art/floor.png"), "differs");
        assert_eq!(o.json["counts"]["differs"], 1);
        assert_eq!(o.json["counts"]["recipe"], 3);
        assert!(
            o.text.contains(
                "differs (its record, run again, gives other pixels):\n  art/floor.png  element floor: 1 pixel differs (6.25%), mean 0.16 a channel\n"
            ),
            "{}",
            o.text
        );
        let entry = o.json["pictures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["file"] == "art/floor.png")
            .unwrap();
        assert_eq!(
            entry["diff"],
            json!({"pixels": 1, "percent": 6.25, "mean": 0.16})
        );
        // No input of it changed, so none is named.
        assert_eq!(o.json["changed_since_build"], json!([]));
        assert!(!o.text.contains("since the build"), "{}", o.text);
        // Without --strict it exits 0 with the same words, and one
        // element alone is checked by its name.
        let loose = run(&check_built(&theme, &src, None, false), &p).unwrap();
        assert_eq!((loose.exit, &loose.text), (0, &o.text));
        let one = run(&check_built(&theme, &src, Some("floor"), true), &p).unwrap();
        assert_eq!(one.exit, 1);
        assert!(
            one.text
                .starts_with("1 picture of element floor: 0 pose; 0 recipe; 1 differs; "),
            "{}",
            one.text
        );
        assert_eq!(
            run(&check_built(&theme, &src, Some("stamp"), true), &p)
                .unwrap()
                .exit,
            0
        );
        // A picture of another size differs, with both sizes; a file
        // that is gone differs too.
        png(&theme.join("art/swatch.png"), 6, 5, [0x3a, 0x2a, 0x5a, 255]);
        fs::remove_file(theme.join("art/stamp.png")).unwrap();
        let o = run(&check_built(&theme, &src, None, false), &p).unwrap();
        assert!(
            o.text.contains(
                "  art/swatch.png  element swatch: 6 pixels differ (20%), mean 22.25 a channel; the rebuild is 6x4, the file 6x5\n"
            ),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(
                "  art/stamp.png  element stamp: 8 pixels differ (100%), mean 132.5 a channel; the file is not there\n"
            ),
            "{}",
            o.text
        );
        // build --write makes each again, and the hand's pixel goes.
        run(&build_cmd(&theme, &src, &[], true), &p).unwrap();
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["counts"]["recipe"], 4);
    }

    /// GitHub issue 124: a record that takes a pose's picture by
    /// `pose:CELL@SHA` is named by the check when the pose has another
    /// picked picture now, as a derived source's input and as a script
    /// step's input of a script that is not run. The record pins the
    /// earlier pick, whose kept picture still reads equal, so before
    /// this the check said nothing. While the pose's pick is the one the
    /// record names, or the source folder has no record of the pose,
    /// nothing is said. And a fit's copy under another entity's name is
    /// the pose's picture of the cell its `fit` line names beside it.
    #[test]
    fn a_pose_input_whose_pose_picked_another_picture_is_named_by_the_check() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = unbuilt_theme(d.path());
        // The pose's earlier pick, kept in the source folder.
        let pose_run = gp_mcp::pose::source_run(&src);
        let pick = pose_run.join("kept/pick.png");
        png(&pick, 4, 4, [9, 9, 9, 255]);
        let was = sha_of_file(&pick);
        fs::rename(&pick, pose_run.join(format!("kept/{was}.png"))).unwrap();
        let from = format!("pose:R01@{was}");
        let flip = |name: &str| Step::Flip {
            on: String::new(),
            name: name.to_owned(),
            across: element::Across::X,
        };
        let records = [
            record(
                "badge",
                Source::Derived(element::Derived {
                    inputs: vec![element::Input {
                        name: "pick".into(),
                        sha256: was.clone(),
                        from: from.clone(),
                    }],
                }),
                vec![flip("flipped")],
                vec![unbuilt("art/badge.png", "flipped", "pic frame-5-0.png")],
            ),
            record(
                "seal",
                Source::Derived(element::Derived { inputs: Vec::new() }),
                vec![
                    Step::Script {
                        run: vec!["/bin/sh".into(), "scripts/stamp.sh".into()],
                        script_sha256: element::UNKNOWN.into(),
                        timeout_s: None,
                        env: BTreeMap::new(),
                        inputs: vec![element::ScriptInput {
                            name: "picked.png".into(),
                            from: from.clone(),
                            sha256: was.clone(),
                        }],
                        outputs: vec![element::ScriptOutput {
                            name: "copied".into(),
                            file: "made.png".into(),
                        }],
                    },
                    flip("sealed"),
                ],
                vec![unbuilt("art/seal.png", "sealed", "pic frame-6-0.png")],
            ),
        ];
        for r in records {
            assert_eq!(element::problems(&r), Vec::<String>::new(), "{}", r.id);
            element::write(&src, &r).unwrap();
        }
        // The hero's copy under another entity's name, cut for itself.
        let art = fs::read_to_string(theme.join("art.txt"))
            .unwrap()
            .replace("pic frame-0-0.png ", "pic sprite-hero-0f ")
            + "pic frame-5-0.png art/badge.png 16 16 0 0\n\
               pic frame-6-0.png art/seal.png 16 16 0 0\n\
               pic sprite-bench-0f art/bench.png 16 16 0 0\n";
        fs::write(theme.join("art.txt"), art).unwrap();
        png(&theme.join("art/bench.png"), 4, 4, [7, 7, 7, 255]);
        fs::write(
            theme.join(MADE_FROM),
            "gp-made-from 1\nsheets sheets.json\ncell sheet-01 R01 sprite-hero-0f\nplaced sprite-bench-0f\nfit model sprite-bench-0f sprite-hero-0f\n",
        )
        .unwrap();
        let moved = |o: &Outcome| -> Vec<String> {
            o.json["changed_since_build"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|l| l.as_str())
                .filter(|l| l.contains("pose R01"))
                .map(str::to_owned)
                .collect()
        };
        let check = || run(&check_scripts(&theme, &src, None, false, false), &p).unwrap();
        // No record of the pose in the source folder: nothing to say.
        assert_eq!(moved(&check()), Vec::<String>::new());
        // The pose's pick is the one the records name.
        let pose = |picked: &str| {
            gp_mcp::pose::write(
                &pose_run,
                &gp_mcp::pose::Record {
                    cell: "R01".into(),
                    picked: picked.to_owned(),
                    approved: true,
                    ..gp_mcp::pose::Record::default()
                },
            )
            .unwrap();
        };
        pose(&was);
        assert_eq!(moved(&check()), Vec::<String>::new());
        // Approved again with another picture.
        let now = "b".repeat(64);
        pose(&now);
        let o = check();
        let tail = format!(
            "pose R01 has another picked picture now: the record names {}, the pose's is bbbbbbbbbbbb. Next: gp theme element repoint with --write names pose:R01@{now} in the record, and then the record is built again",
            short(&was)
        );
        assert_eq!(
            moved(&o),
            [
                format!("badge: input pick ({from}): {tail}"),
                format!("seal: step 1's input picked.png ({from}): {tail}"),
            ]
        );
        assert!(
            o.text
                .contains(&format!("changed since the record was built:\n  badge: input pick ({from}): pose R01 has another picked picture now")),
            "{}",
            o.text
        );
        // The catalogue's reader has the same lines, and the copy's cell.
        let c = classified("mosshop", "hilltop", Some(&theme), Some(&src)).unwrap();
        assert_eq!(
            c.since.iter().filter(|l| l.contains("pose R01")).count(),
            2,
            "{:?}",
            c.since
        );
        let bench = c
            .pictures
            .iter()
            .find(|x| x.file == "art/bench.png")
            .unwrap();
        assert_eq!(bench.class, class::POSE);
        assert_eq!(bench.cell.as_deref(), Some("R01"));
    }

    /// An input whose bytes changed since the record was built is named
    /// stale with both hashes, for a derived source's input and a script
    /// step's; a script whose own bytes changed is reported, whether or
    /// not its result still equals the file.
    #[test]
    fn a_changed_input_and_a_changed_script_are_named_since_the_build() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = built_theme(d.path());
        let short_of = |f: &Path| short(&sha_of_file(f)).to_owned();
        // The script edited, to the same effect: its picture is still a
        // recipe, and the change is reported.
        let script = src.join("scripts/stamp.sh");
        let script_was = short_of(&script);
        fs::write(
            &script,
            "# a note\ncp \"$GP_ELEMENT_IN/plank.png\" made.png\n",
        )
        .unwrap();
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(class_of(&o, "art/stamp.png"), "recipe");
        let line = format!(
            "stamp: the script scripts/stamp.sh (step 1) changed since the build: recorded {script_was}, now {}",
            short_of(&script)
        );
        assert_eq!(o.json["changed_since_build"], json!([line]));
        assert!(
            o.text
                .contains(&format!("changed since the record was built:\n  {line}\n")),
            "{}",
            o.text
        );
        // The script edited to another effect: its picture differs, and
        // the script is named under it.
        fs::write(&script, "cp \"$HOME/script/blank.png\" made.png\n").unwrap();
        png(&src.join("scripts/blank.png"), 4, 2, [9, 9, 9, 255]);
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 1);
        assert_eq!(class_of(&o, "art/stamp.png"), "differs");
        assert!(
            o.text.contains(&format!(
                "  art/stamp.png  element stamp: 8 pixels differ (100%), mean 62.56 a channel\n    the script scripts/stamp.sh (step 1) changed since the build: recorded {script_was}, now {}\n",
                short_of(&script)
            )),
            "{}",
            o.text
        );
        // Put back, and the plank, an input of three records, edited:
        // each of their pictures differs and names the input.
        fs::write(&script, "cp \"$GP_ELEMENT_IN/plank.png\" made.png\n").unwrap();
        let plank = theme.join("art/plank.png");
        let plank_was = short_of(&plank);
        let mut img = Rgba::load(&plank).unwrap();
        img.set(0, 0, [255, 255, 255, 255]);
        fs::write(&plank, img.png()).unwrap();
        let now = short_of(&plank);
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 1);
        assert_eq!(class_of(&o, "art/plank.png"), "adopted, changed");
        for file in ["art/plank-left.png", "art/floor.png", "art/stamp.png"] {
            assert_eq!(class_of(&o, file), "differs", "{}", o.text);
        }
        assert_eq!(class_of(&o, "art/swatch.png"), "recipe");
        let derived = format!(
            "input plank (theme:art/plank.png) changed since the build: recorded {plank_was}, now {now}"
        );
        let scripted = format!(
            "step 1's input plank.png (theme:art/plank.png) changed since the build: recorded {plank_was}, now {now}"
        );
        assert!(
            o.text.contains(&format!(
                "  art/plank-left.png  element plank-left: 1 pixel differs (12.5%), mean 16.41 a channel\n    {derived}\n"
            )),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(&format!(
                "  art/stamp.png  element stamp: 1 pixel differs (12.5%), mean 16.41 a channel\n    {scripted}\n"
            )),
            "{}",
            o.text
        );
        assert_eq!(
            o.json["changed_since_build"],
            json!([
                format!("floor: {derived}"),
                format!("plank-left: {derived}"),
                format!("stamp: {scripted}"),
            ])
        );
        let entry = o.json["pictures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["file"] == "art/floor.png")
            .unwrap();
        assert_eq!(entry["since"], json!([derived]));
        // build says the same under each record, and with --write takes
        // the input as it is now: nothing is stale after.
        let b = run(&build_cmd(&theme, &src, &["floor"], false), &p).unwrap();
        assert!(
            b.text.contains(&format!(
                "floor: art/floor.png differs: 2 pixels differ (12.5%), mean 16.41 a channel\n    {derived}\n"
            )),
            "{}",
            b.text
        );
        run(&build_cmd(&theme, &src, &[], true), &p).unwrap();
        let o = run(&check_built(&theme, &src, None, false), &p).unwrap();
        assert_eq!(o.json["changed_since_build"], json!([]));
        assert_eq!(o.json["counts"]["recipe"], 4);
        assert_eq!(o.json["counts"]["adopted, changed"], 1);
    }

    /// A record that can't be built is said so by build, which exits 1,
    /// and by check among the records with something wrong, where its
    /// picture is classed by its hash and --strict fails: a script that
    /// writes nothing (with its stderr), a drawing of a shape other than
    /// fill (by name), a prompt whose result is not kept, an input that
    /// is not there. A prompt's kept result is its source's picture.
    #[test]
    fn a_record_that_cant_be_built_is_named_and_fails_strict() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = built_theme(d.path());
        assert_eq!(
            run(&check_built(&theme, &src, None, true), &p)
                .unwrap()
                .exit,
            0
        );
        // The script writes nothing now.
        fs::write(src.join("scripts/stamp.sh"), "echo the paint ran out >&2\n").unwrap();
        let why = "step 1 (script): the script scripts/stamp.sh ended well and wrote no made.png (its output \"copied\"); its stderr ends:\n    the paint ran out";
        let b = run(&build_cmd(&theme, &src, &["stamp"], true), &p).unwrap();
        assert_eq!(b.exit, 1);
        assert_eq!(
            b.text,
            format!(
                "stamp: not built: {why}\n0 outputs equal, 0 differ; 1 record not built; written\n"
            )
        );
        let o = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(o.exit, 1);
        // Its picture is as recorded, by its hash; the record is named.
        assert_eq!(class_of(&o, "art/stamp.png"), "recorded");
        assert!(
            o.text.contains(
                "recorded (the record's hash is the file's; its record was not run: it could not be built, or it has a script step, see below):\n  art/stamp.png  element stamp\n"
            ),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(&format!(
                "records with something wrong:\n  stamp: can't be built: {why}\n"
            )),
            "{}",
            o.text
        );
        assert_eq!(
            run(&check_built(&theme, &src, None, false), &p)
                .unwrap()
                .exit,
            0
        );
        // Another element's own check is not failed by it.
        assert_eq!(
            run(&check_built(&theme, &src, Some("floor"), true), &p)
                .unwrap()
                .exit,
            0
        );
        assert_eq!(
            run(&check_built(&theme, &src, Some("stamp"), true), &p)
                .unwrap()
                .exit,
            1
        );
        fs::write(
            src.join("scripts/stamp.sh"),
            "cp \"$GP_ELEMENT_IN/plank.png\" made.png\n",
        )
        .unwrap();

        // A drawing with a rounded_rect is drawn (GitHub issue 178).
        let mut swatch = element::read(&src, "swatch").unwrap();
        if let Source::Drawn(dr) = &mut swatch.source {
            dr.draw.push(element::Shape::RoundedRect {
                at: [1, 1, 2, 2],
                radius: 1,
                color: "ffffff".into(),
            });
        }
        element::write(&src, &swatch).unwrap();
        let b = run(&build_cmd(&theme, &src, &["swatch"], false), &p).unwrap();
        assert_eq!(b.exit, 0, "{}", b.text);
        assert!(
            b.text.starts_with("swatch: art/swatch.png ") && !b.text.contains("not built"),
            "{}",
            b.text
        );
        // An input that is not there.
        let mut left = element::read(&src, "plank-left").unwrap();
        if let Source::Derived(dv) = &mut left.source {
            dv.inputs[0].from = "file:samples/plank.png".into();
        }
        element::write(&src, &left).unwrap();
        let b = run(&build_cmd(&theme, &src, &["plank-left"], false), &p).unwrap();
        assert_eq!(b.exit, 1);
        assert!(
            b.text
                .starts_with("plank-left: not built: input plank: file:samples/plank.png: "),
            "{}",
            b.text
        );
        // The same file kept in the source folder is read from there.
        fs::create_dir_all(src.join("samples")).unwrap();
        fs::copy(theme.join("art/plank.png"), src.join("samples/plank.png")).unwrap();
        let b = run(&build_cmd(&theme, &src, &["plank-left"], false), &p).unwrap();
        assert!(
            b.text.starts_with("plank-left: art/plank-left.png equal\n"),
            "{}",
            b.text
        );
        // A prompt source: its kept result is the source's picture, by
        // its hash, and no call is made; one not kept can't be built.
        let result = fs::read(theme.join("art/plank.png")).unwrap();
        let sha = element::sha_of(&result);
        let unknown = || element::UNKNOWN.to_owned();
        let floor = record(
            "floor",
            Source::Prompt(element::Prompt {
                model_version: String::new(),
                seed: None,
                model: unknown(),
                ratio: unknown(),
                quality: unknown(),
                prompt: "Planks.".into(),
                call: unknown(),
                result: sha.clone(),
                own: BTreeMap::new(),
                layers: Vec::new(),
                references: Vec::new(),
                nudge: None,
            }),
            vec![Step::Tile {
                on: String::new(),
                name: "run".into(),
                size: [8, 2],
                mirror: true,
            }],
            element::read(&src, "floor").unwrap().outputs,
        );
        element::write(&src, &floor).unwrap();
        let b = run(&build_cmd(&theme, &src, &["floor"], false), &p).unwrap();
        assert_eq!(b.exit, 1);
        assert!(
            b.text
                .contains("floor: not built: its prompt's result is not kept: "),
            "{}",
            b.text
        );
        assert!(b.text.contains("gp makes no call"), "{}", b.text);
        fs::create_dir_all(element::kept(&src)).unwrap();
        fs::write(element::kept(&src).join(format!("{sha}.png")), &result).unwrap();
        let b = run(&build_cmd(&theme, &src, &["floor"], false), &p).unwrap();
        assert_eq!(b.exit, 0);
        assert!(
            b.text.starts_with("floor: art/floor.png equal\n"),
            "{}",
            b.text
        );
        // A kept file whose bytes are not its name's is refused.
        fs::write(element::kept(&src).join(format!("{sha}.png")), b"other").unwrap();
        let b = run(&build_cmd(&theme, &src, &["floor"], false), &p).unwrap();
        assert!(
            b.text.contains("is not the picture its name says"),
            "{}",
            b.text
        );
    }

    /// An unreadable or faulty record fails --strict, with records run
    /// and with --no-build, though every picture is in a passing class.
    #[test]
    fn an_unreadable_or_faulty_record_fails_strict() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = built_theme(d.path());
        let exits = |theme: &Path, src: &Path| {
            (
                run(&check_built(theme, src, None, true), &p).unwrap().exit,
                run(&check(theme, src, None, true), &p).unwrap().exit,
                run(&check(theme, src, None, false), &p).unwrap().exit,
            )
        };
        assert_eq!(exits(&theme, &src), (0, 0, 0));
        // A file that is no record.
        let odd = element::dir(&src).join("odd.toml");
        fs::write(&odd, "format = \"gp-element 1\"\nid = \"odd\"\n").unwrap();
        assert_eq!(exits(&theme, &src), (1, 1, 0));
        let o = run(&check(&theme, &src, None, true), &p).unwrap();
        assert!(
            o.text.contains("records with something wrong:\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("odd.toml"), "{}", o.text);
        // Every picture is still in a class that passes.
        assert_eq!(o.json["counts"]["none"], 0);
        assert_eq!(o.json["counts"]["changed"], 0);
        fs::remove_file(&odd).unwrap();
        assert_eq!(exits(&theme, &src), (0, 0, 0));
        // A record that reads and has a fault: an approval of a file it
        // does not write.
        let mut swatch = element::read(&src, "swatch").unwrap();
        swatch.approved = Some(element::Approved {
            at_ms: 1,
            gp: String::new(),
            outputs: vec![element::ApprovedOutput {
                file: "art/gone.png".into(),
                sha256: ZEROS.into(),
            }],
        });
        element::write(&src, &swatch).unwrap();
        assert_eq!(exits(&theme, &src), (1, 1, 0));
        // Only its own element's check fails for it.
        assert_eq!(
            run(&check(&theme, &src, Some("floor"), true), &p)
                .unwrap()
                .exit,
            0
        );
        assert_eq!(
            run(&check(&theme, &src, Some("swatch"), true), &p)
                .unwrap()
                .exit,
            1
        );
    }

    /// Found on a real theme: a fit's plain copy of a pose's part under
    /// another entity's name (`placed NAME`, with the name in the fit's
    /// own `fit` line) was classed none. It is a pose's picture; a
    /// picture `gp theme look cut` placed is not, and a cut of a name a
    /// fit placed takes the name off the `fit` line. A made-from.txt from
    /// before fits wrote `fit` lines tells by the bytes.
    #[test]
    fn a_fits_plain_copy_of_a_poses_part_is_classed_pose() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = (d.path().join("theme"), d.path().join("src"));
        // The hero's cell lists the hero and its cup; the cup's picture
        // is copied under the shelf's name (frame-2) in bank 3 too; the
        // lamp was cut from a returned picture; the stool was copied by a
        // fit older than `fit` lines, and the rug placed with other bytes.
        png(&theme.join("art/hero.png"), 4, 4, [1, 2, 3, 255]);
        png(&theme.join("art/cup.png"), 2, 2, [9, 9, 9, 255]);
        png(&theme.join("art/shelf-cup.png"), 2, 2, [9, 9, 9, 254]);
        png(&theme.join("art/shelf-cup-bank3.png"), 2, 2, [9, 9, 9, 253]);
        png(&theme.join("art/lamp.png"), 3, 3, [50, 50, 0, 255]);
        png(&theme.join("art/stool.png"), 2, 2, [9, 9, 9, 255]);
        png(&theme.join("art/rug.png"), 2, 2, [7, 7, 7, 255]);
        fs::write(
            theme.join("art.txt"),
            "gp-art 1\nscale 4\n\
             pic frame-0-0.png art/hero.png 16 16 0 0\n\
             pic frame-1-0.png art/cup.png 16 16 0 0\n\
             pic frame-2-0.png art/shelf-cup.png 16 16 0 0\n\
             pic frame-2-0.png@3 art/shelf-cup-bank3.png 16 16 0 0\n\
             pic frame-3-0.png art/lamp.png 16 16 0 0\n\
             pic frame-4-0.png art/stool.png 16 16 0 0\n\
             pic frame-5-0.png art/rug.png 16 16 0 0\n",
        )
        .unwrap();
        let rules = ArtRules::read(&fs::read_to_string(theme.join("art.txt")).unwrap()).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        // As a fit writes it: its cell, its copies each a `placed` line,
        // and one `fit` line naming every picture it drew.
        fs::write(
            theme.join(MADE_FROM),
            "gp-made-from 1\nsheets sheets.json\n\
             cell sheet-01 R01 frame-0-0.png frame-1-0.png\n\
             placed frame-2-0.png\n\
             placed frame-2-0.png@3\n\
             placed frame-3-0.png\n\
             placed frame-4-0.png frame-5-0.png\n\
             fit model frame-0-0.png frame-1-0.png frame-2-0.png frame-2-0.png@3\n",
        )
        .unwrap();
        let classes = |theme: &Path| -> Vec<(String, String)> {
            let o = run(&check(theme, &src, None, false), &p).unwrap();
            let mut all: Vec<(String, String)> = o.json["pictures"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e["file"]
                            .as_str()
                            .unwrap()
                            .trim_start_matches("art/")
                            .to_owned(),
                        e["class"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            all.sort();
            all
        };
        let want = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
                .collect()
        };
        assert_eq!(
            classes(&theme),
            want(&[
                ("cup.png", "pose"),
                ("hero.png", "pose"),
                // The cut's picture has no record.
                ("lamp.png", "none"),
                // Placed by nothing a `fit` line names, with bytes of its
                // own: no pose's.
                ("rug.png", "none"),
                // The fit's plain copies, banked or not.
                ("shelf-cup-bank3.png", "pose"),
                ("shelf-cup.png", "pose"),
                // No `fit` line names it, and its bytes are the cup's.
                ("stool.png", "pose"),
            ])
        );
        // A pose's picture is never adopted, so --all-unrecorded takes
        // the lamp and the rug alone.
        let o = run(&adopt_cmd(&theme, &src, &[], None, true, false), &p).unwrap();
        assert!(o.text.contains("2 records would be written"), "{}", o.text);
        let e = run(
            &adopt_cmd(&theme, &src, &["art/shelf-cup.png"], None, false, false),
            &p,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("is a pose's picture"), "{e}");
        // The shelf's cup cut from a returned picture in place of the
        // fit's copy: the cut takes the name off the `fit` line, and the
        // picture is the theme's own, with no record.
        let mut returned = Rgba::new(40, 40);
        returned.pixels.fill([255, 255, 255, 255]);
        for y in 10..30 {
            for x in 10..30 {
                returned.set(x, y, [0, 90, 200, 255]);
            }
        }
        let image = d.path().join("returned.png");
        fs::write(&image, returned.png()).unwrap();
        crate::theme_look_cut::cut_cmd(
            &crate::theme_look_cut::CutArgs {
                image,
                out: Some(theme.join("art/shelf-cup.png")),
                size: Some("2x2".into()),
                key: None,
                flip: false,
                lean: 0.0,
                each: false,
                for_names: vec!["frame-2-0.png".into()],
                theme: None,
                piece: None,
                class: None,
                game: None,
                rom: None,
                dry_run: false,
            },
            &p,
        )
        .unwrap();
        let made = fs::read_to_string(theme.join(MADE_FROM)).unwrap();
        assert!(
            made.contains("fit model frame-0-0.png frame-1-0.png frame-2-0.png@3\n"),
            "{made}"
        );
        assert!(made.ends_with("placed frame-2-0.png\n"), "{made}");
        let now = classes(&theme);
        assert!(
            now.contains(&("shelf-cup.png".to_owned(), "none".to_owned())),
            "{now:?}"
        );
        assert!(
            now.contains(&("shelf-cup-bank3.png".to_owned(), "pose".to_owned())),
            "{now:?}"
        );
    }

    /// new prints a record of each kind without --write and writes it
    /// with it; the record reads with nothing wrong, its picture differs
    /// until built, and `build --write` makes a drawn one a recipe. An id
    /// that has a record is refused.
    #[test]
    fn new_writes_a_record_to_fill_in_and_build_makes_it_a_recipe() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = built_theme(d.path());
        let mut art = fs::read_to_string(theme.join("art.txt")).unwrap();
        art.push_str(
            "pic frame-5-0.png art/sky.png 16 16 0 0\npic frame-6-0.png art/sky.png 16 16 0 0\n",
        );
        fs::write(theme.join("art.txt"), art).unwrap();
        let new_cmd = |id: &str, kind: KindArg, out: &[&str], write: bool| ElementCmd::New {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            id: id.to_owned(),
            kind,
            out: out.iter().map(|o| (*o).to_owned()).collect(),
            like: None,
            outline: false,
            shown_with: Vec::new(),
            write,
            src: Some(src.clone()),
            theme_dir: Some(theme.clone()),
        };
        let o = run(&new_cmd("sky", KindArg::Drawn, &[], false), &p).unwrap();
        assert!(o.text.starts_with("would write "), "{}", o.text);
        assert!(
            o.text.contains("nothing was written: give --write"),
            "{}",
            o.text
        );
        assert!(!element::record_path(&src, "sky").exists());
        let o = run(&new_cmd("sky", KindArg::Drawn, &[], true), &p).unwrap();
        assert!(o.text.starts_with("wrote "), "{}", o.text);
        assert!(
            o.text.contains(
                "format = \"gp-element 1\"\nid = \"sky\"\n\n[source]\nkind = \"drawn\"\ncanvas = [16, 16]\n\n[[source.draw]]\nshape = \"fill\"\ncolor = \"808080\"\n\n[[output]]\nfile = \"art/sky.png\"\nfrom = \"source\"\nsize = [1, 1]\n"
            ),
            "{}",
            o.text
        );
        let r = element::read(&src, "sky").unwrap();
        assert_eq!(element::problems(&r), Vec::<String>::new());
        // The lines art.txt feeds it to, as adopt finds them.
        assert_eq!(
            r.outputs[0].feeds,
            ["pic frame-5-0.png", "pic frame-6-0.png"]
        );
        assert_eq!(r.outputs[0].sha256, ZEROS);
        // Not built yet: its picture is not there, so it differs.
        let c = run(&check_built(&theme, &src, None, false), &p).unwrap();
        assert_eq!(class_of(&c, "art/sky.png"), "differs");
        run(&build_cmd(&theme, &src, &["sky"], true), &p).unwrap();
        let c = run(&check_built(&theme, &src, None, true), &p).unwrap();
        assert_eq!(class_of(&c, "art/sky.png"), "recipe");
        assert_eq!(c.exit, 0, "{}", c.text);
        let sky = Rgba::load(&theme.join("art/sky.png")).unwrap();
        assert_eq!((sky.width, sky.height), (16, 16));
        assert!(sky.pixels.iter().all(|c| *c == [128, 128, 128, 255]));
        // Refused: an id with a record, and one that can't name one.
        let e = run(&new_cmd("sky", KindArg::Derived, &[], true), &p)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("element sky has a record"), "{e}");
        assert!(run(&new_cmd("Sky Two", KindArg::Drawn, &[], true), &p).is_err());
        // The other kinds, each with the files --out names.
        let o = run(
            &new_cmd(
                "tap",
                KindArg::Script,
                &["theme/art/tap.png", "art/tap-on.png"],
                true,
            ),
            &p,
        )
        .unwrap();
        assert!(
            o.text.contains(
                "[[step]]\nop = \"script\"\nrun = [\"python3\", \"scripts/tap.py\"]\nscript_sha256 = \"unknown\"\n\n[[step.outputs]]\nname = \"made\"\nfile = \"made.png\"\n"
            ),
            "{}",
            o.text
        );
        let r = element::read(&src, "tap").unwrap();
        assert_eq!(element::problems(&r), Vec::<String>::new());
        let files: Vec<&str> = r.outputs.iter().map(|o| o.file.as_str()).collect();
        assert_eq!(files, ["art/tap.png", "art/tap-on.png"]);
        assert!(r.outputs.iter().all(|o| o.from == "made"));
        run(&new_cmd("mirror", KindArg::Derived, &[], true), &p).unwrap();
        let r = element::read(&src, "mirror").unwrap();
        assert_eq!(element::problems(&r), Vec::<String>::new());
        assert_eq!(r.source.kind(), "derived");
        assert_eq!(r.steps.len(), 1);
        assert_eq!(r.outputs[0].file, "art/mirror.png");
        // Until its input is named for real, build says what is missing.
        let b = run(&build_cmd(&theme, &src, &["mirror"], false), &p).unwrap();
        assert_eq!(b.exit, 1);
        assert!(
            b.text
                .starts_with("mirror: not built: input base: theme:art/BASE.png: "),
            "{}",
            b.text
        );
    }

    /// Where an input's `from` is read: the theme's file for `theme:` and
    /// `element:`, the source folder's for `file:`, and for `pose:` the
    /// source folder's copy of that picture of the pose, in the three
    /// places one is kept; anything else, and a path that climbs out, is
    /// refused.
    #[test]
    fn an_input_is_read_from_where_its_from_says() {
        let d = tempfile::tempdir().unwrap();
        let f = Folders {
            theme: d.path().join("theme"),
            src: d.path().join("src"),
        };
        assert_eq!(
            from_file(&f, "theme:art/plank.png").unwrap(),
            f.theme.join("art/plank.png")
        );
        assert_eq!(
            from_file(&f, "element:plank#art/plank.png").unwrap(),
            f.theme.join("art/plank.png")
        );
        assert_eq!(
            from_file(&f, "file:samples/plank.png").unwrap(),
            f.src.join("samples/plank.png")
        );
        let sha = "ab".repeat(32);
        let pose = format!("pose:R01@{sha}");
        let e = from_file(&f, &pose).unwrap_err();
        assert!(e.contains("keeps no picture"), "{e}");
        let places = [
            element::kept(&f.src).join(format!("{sha}.png")),
            f.src.join(format!("pose-run/kept/{sha}.png")),
            f.src.join(format!("pose-run/poses/R01/{sha}.png")),
        ];
        // Each place found, the pose's own folder before the kept ones.
        for place in &places {
            png(place, 1, 1, [1, 1, 1, 255]);
            assert_eq!(&from_file(&f, &pose).unwrap(), place);
        }
        for bad in [
            "theme:../outside.png",
            "theme:/etc/hosts",
            "file:a/../../b.png",
            "element:plank",
            "pose:R01",
            "pose:../R01@ab",
            "picture:run",
            "https://example.invalid/x.png",
            "plank.png",
        ] {
            let e = from_file(&f, bad).unwrap_err();
            assert!(e.contains("is not element:ID#FILE"), "{bad}: {e}");
        }
    }

    /// An `element:ID#FILE` input whose output is kept unshipped (under
    /// the source's elements/unshipped, GitHub issue 263) is read from
    /// there, and a record that takes it builds; the theme's file is read
    /// first when there is one, and `theme:FILE` stays the theme's.
    #[test]
    fn an_element_input_kept_unshipped_is_read_from_the_source() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (theme, src) = made_up(d.path());
        let f = Folders {
            theme: theme.clone(),
            src: src.clone(),
        };
        // The lamp's output moved under the source, as approve keeps an
        // output nothing in art.txt draws.
        let kept = unshipped_path(&f, "art/lamp.png");
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::rename(theme.join("art/lamp.png"), &kept).unwrap();
        assert_eq!(from_file(&f, "element:lamp#art/lamp.png").unwrap(), kept);
        assert_eq!(
            from_file(&f, "theme:art/lamp.png").unwrap(),
            theme.join("art/lamp.png")
        );
        let o = run(&build_cmd(&theme, &src, &["door"], false), &p).unwrap();
        assert!(!o.text.contains("not built"), "{}", o.text);
        assert!(o.text.contains("door: art/door.png"), "{}", o.text);
        // With a file in the theme too, the theme's is read.
        png(&theme.join("art/lamp.png"), 8, 5, [9, 9, 9, 255]);
        assert_eq!(
            from_file(&f, "element:lamp#art/lamp.png").unwrap(),
            theme.join("art/lamp.png")
        );
    }
}
