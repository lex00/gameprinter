//! `gp theme pose`: a theme's poses, in its run (docs/theme-kit.md;
//! GitHub issue 109; gp_mcp::pose). Among its commands:
//!
//! - `figure-box` says where a pose's figure is in its original, leaving
//!   out what the game draws itself, or clears it. It writes the pose's
//!   record (`poses/CELL.toml`) and makes no call.
//! - `prune` lists, and with `--write` takes away, the pictures of each
//!   approved pose's candidates made before its approved one (docs/theme-kit.md,
//!   "Pruning old candidates"; GitHub issue 113; gp_mcp::pose::prune).
//! - `show` prints one pose's record, and for an approved pose its recipe:
//!   all that made its picture (docs/theme-kit.md, "An approved pose's
//!   recipe"; GitHub issue 114). `recipe-check` lists each approved pose
//!   with what its recipe lacks, and `recipe-fill` fills the recipes of
//!   poses approved before it was kept from what the run still records.
//! - `unapprove` takes the approval off poses as the owner said, keeping
//!   the rest of their records, and says what the theme still draws for
//!   them (crate::theme_pose_unapprove).
//! - `keep` writes the owner's decision that approved poses' pictures stay
//!   as they are into their records, with what it was decided against
//!   (docs/theme-kit.md, "A pose kept as approved"; GitHub issue 101;
//!   gp_mcp::pose::keep), and `keep --remove` takes it back.
//! - `move` copies a theme's run folder's text into the pose run its
//!   source folder keeps in the games checkout and links the run to it,
//!   so the run has one store and a commit of the checkout lands its
//!   changes (gp_mcp::pose::move_to_source; GitHub issue 141).
//! - `calls` holds the run's ledger to its poses' candidates files, and
//!   `backfill` writes the lines the ledger says are owed
//!   (crate::theme_pose_calls; GitHub issue 177).
//! - `refs` makes each picture of the original the records name again
//!   from the player's ROM and compares it by sha256 (GitHub issue 129;
//!   crate::theme_pose_refs).
//! - `make` makes every pose of one new character, each one paid call
//!   that sends the original, its outline and a look, and `sheet` draws the originals over
//!   the candidates for the owner's picks (docs/theme-kit.md, "A new
//!   character's poses"; crate::theme_pose_make, crate::theme_pose_sheet).
//!
//! Where the records are (docs/theme-kit.md, "Where a pose's record
//! lives"; GitHub issue 129). The pose run the theme's source folder
//! keeps in the games repo (`GAME/themes/THEME-src/pose-run`) is the truth
//! for approved poses and their decisions; the run folder in the home is
//! working space. `recipe-check` reads the source's, and the home's only
//! for a theme with none there. `keep` and `recipe-fill` write the
//! source's record and the home's alike, and commit the source's records
//! in the games checkout. `figure-box`, `prune` and `show` work
//! in the home, on candidates and poses that are not approved.

use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_mcp::pose;
use serde_json::json;

use crate::Outcome;

#[derive(Subcommand)]
pub enum PoseCmd {
    /// Change one region of a pose's picture, or of an element's with
    /// --element, and leave the rest as it is (GitHub issues 265 and 180).
    /// The region is boxes in the picture's pixels (--box X,Y,W,H, once or
    /// more), parts of the figure (--part), colours of the original
    /// (--colour) or a mask file the picture's size (--mask: white may
    /// change, black stays), less the ground the game draws through unless
    /// --no-keep-ground. One paid call sends the candidate named by --from
    /// (else the pose's picked picture, else its newest), the pose's own
    /// references (@orig, @outline and @look, as the reference rule says),
    /// the mask and --words to a model that draws inside a mask, and asks
    /// for --count results. gp pastes each result back through
    /// the mask, so a pixel outside the region is the source's whatever
    /// the model returned, and keeps it as a new candidate of the pose
    /// whose line names the candidate it is an edit of, the mask (kept as
    /// kept/SHA.png) and the task. Nothing is approved: the rounds wait on
    /// the pending page. An approved pose needs --redo, the owner's word,
    /// and keeps its approved picture until they approve another.
    /// --dry-run prints the region's size and the credits and sends
    /// nothing; --preview FILE writes the picture with the region tinted.
    /// --result FILE takes in a picture a call already made (with --task
    /// and --credits), with no call. It needs --yes, as gp theme generate
    /// does.
    Edit {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// The pose: a cell of the theme's sheet (R01); with --element, an
        /// element's record name.
        cell: String,
        /// CELL is an element of the theme's source: its candidate's kept
        /// picture is edited and the result is a new candidate of it.
        #[arg(long)]
        element: bool,
        /// The candidate to edit, by the start of its sha256.
        #[arg(long, value_name = "SHAPREFIX")]
        from: Option<String>,
        /// A box of the region, in the candidate picture's pixels.
        #[arg(long = "box", value_name = "X,Y,W,H")]
        boxes: Vec<String>,
        /// A part of the pose's figure as the region: its picture's name or
        /// its number in the figure (from 1), the board sprite's box.
        #[arg(long = "part", value_name = "NAME|N")]
        parts: Vec<String>,
        /// A colour of the original as the region: its pixels that show it
        /// (a channel at most NEAR from it, 24 by default). With --box or
        /// --part, only what of those shows it.
        #[arg(long = "colour", value_name = "RRGGBB[:NEAR]")]
        colours: Vec<String>,
        /// A mask the picture's size: white may change, black stays.
        #[arg(long, value_name = "FILE", conflicts_with = "boxes")]
        mask: Option<PathBuf>,
        /// Let the model draw on the ground inside the region too.
        #[arg(long)]
        no_keep_ground: bool,
        /// What the region should show, in a sentence or two.
        #[arg(long, value_name = "TEXT")]
        words: String,
        /// The model: one that takes a mask.
        #[arg(long, default_value = "ideogram_4_6", value_parser = crate::theme_pose_edit::MODELS)]
        model: String,
        /// medium or high.
        #[arg(long, default_value = "medium", value_parser = ["medium", "high"])]
        quality: String,
        /// How many results the one call asks for, 1 to 8.
        #[arg(long, default_value_t = 2)]
        count: u32,
        /// Hold the changed region to a palette after the call, since no
        /// model holds one: `RRGGBB` colours separated by commas, or
        /// `source` (`source:N`) for the commonest 64 (N) colours of the
        /// picture edited. Each solid pixel of the region goes to the
        /// nearest colour.
        #[arg(long, value_name = "COLOURS")]
        palette: Option<String>,
        /// The owner said to make this approved pose again.
        #[arg(long)]
        redo: bool,
        /// Leave the region as the model made it: no snap to the theme's
        /// palette and pixel grid after the call. The candidate says so.
        #[arg(long)]
        no_snap: bool,
        /// A picture a call already made, taken in with no call.
        #[arg(long, value_name = "FILE", requires = "task")]
        result: Option<PathBuf>,
        /// The task that made --result.
        #[arg(long, value_name = "ID")]
        task: Option<String>,
        /// What --result cost, in credits.
        #[arg(long, value_name = "N")]
        credits: Option<u32>,
        /// Write the picture with the region tinted to this file.
        #[arg(long, value_name = "FILE")]
        preview: Option<PathBuf>,
        /// The run folder, when it is not the home's.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The service's address.
        #[arg(long, default_value = crate::theme_runway::API, hide = true)]
        api: String,
        /// Print the region and the cost; send and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Yes to the cost.
        #[arg(long)]
        yes: bool,
    },
    /// Say where a pose's figure is in its original, for a pose whose
    /// original also holds something the game draws itself (an object above
    /// the figure that the prompt leaves out): X Y W H, a box in the pixels
    /// of the original the pose editor shows (poses/CELL/original.png in
    /// the theme's run folder, 4 pixels a game pixel). With it, `gp theme
    /// generate --enhance` and the editor's APPROVE fit the result's figure
    /// onto the box, standing on its bottom, `@outline` is cut from the box
    /// alone and the outline score is measured inside it. --clear takes the
    /// box away, and the pose is placed as before. With neither, prints the
    /// box. Refused for an approved pose. Writes the pose's record in the
    /// run folder and makes no call.
    FigureBox {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The pose: a cell of the theme's sheet (R01).
        cell: String,
        /// The box: its left, top, width and height.
        #[arg(value_names = ["X", "Y", "W", "H"], num_args = 4, conflicts_with = "clear")]
        r#box: Vec<u32>,
        /// Take the pose's figure box away.
        #[arg(long)]
        clear: bool,
    },
    /// List, and with --write take away, a theme run's old pose
    /// candidates: for each approved pose, the pictures of the candidates
    /// made before its approved one. A pruned candidate's line stays in the
    /// pose's candidates, marked pruned, so the words every round sent are
    /// still on record; only its picture goes, and it can't be picked or
    /// approved after. Left as they are: the approved candidate and every
    /// candidate made after it, the newest --keep of the older ones, a
    /// picture another pose's look is (or was when that pose's approved
    /// picture was made), a picture a file in the run's refs folder is a
    /// copy of, and everything of a pose that isn't approved. The run's
    /// ledger and its kept references are never touched. Without --write it
    /// writes nothing: it prints what would go and the bytes.
    Prune {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// Take the pictures away and mark their lines. Without it, a list
        /// only.
        #[arg(long)]
        write: bool,
        /// How many of the newest older candidates each pose keeps.
        #[arg(long, value_name = "N", default_value_t = 0)]
        keep: usize,
    },
    /// One pose of a theme's run as its record keeps it: whether it is
    /// approved, its model, its candidates, and for an approved pose its
    /// recipe, all that made the approved picture: the model and what it
    /// was sent besides the prompt (ratio, quality, the result's size),
    /// the prompt, each reference by its sha256 with what it was (the
    /// original's frame, its outline, another pose's candidate as the look,
    /// the pose's own earlier picture, a file of the run's refs folder),
    /// the versions of the prompt layers it was composed from and the
    /// pose's own parts, its figure box, where it was pasted, its outline
    /// score, the paid call in the ledger and gp's version. A field nothing
    /// recorded says unknown. Writes nothing.
    Show {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The pose: a cell of the theme's sheet (R01).
        cell: String,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// List each approved pose of a theme's run with the state of its
    /// recipe: complete, the fields that say unknown (a pose approved, or
    /// a candidate made, before the recipe was kept), or a picture the
    /// recipe names by hash that the run no longer has (the approved
    /// picture, the look it was made with, its own earlier picture, a file
    /// of the run's refs folder). A picture of the original's own art is
    /// named by hash only and drawn again from your ROM, so it is not
    /// looked for. Exits 1 when any recipe is not complete. Writes nothing.
    /// The poses are read from the pose run the theme's source folder
    /// keeps in the games checkout (GAME/themes/THEME-src/pose-run), which
    /// is the truth for approved poses and their decisions. A theme with
    /// none there has landed no pose: its run folder in the home is read,
    /// and the output says so.
    RecipeCheck {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src
        /// in the games checkout.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Fill the recipes of a theme run's approved poses from what the run
    /// still records, for poses approved before the recipe was kept: the
    /// model, prompt and outline score from the approved candidate's line,
    /// the paid call and its task from the ledger, the model's settings and
    /// each reference's hash from the record the enhance run wrote beside
    /// the pose's last result when that is still the approved picture, and
    /// the prompt layers' versions from their history, by the words the
    /// approved prompt holds. What nothing records is marked unknown.
    /// Without --write it writes nothing: it lists what would be filled and
    /// what stays unknown. No call is made. The records filled are the
    /// ones the theme's source folder keeps in the games checkout
    /// (GAME/themes/THEME-src/pose-run), from what that folder and the run
    /// folder in the home record. What the home's record of the same
    /// approved picture knows is taken first, and no known field of
    /// either is written over with unknown. The home's records of the
    /// same approved pictures are written the same, and the records the
    /// games checkout tracks are committed there by path; the run's whole
    /// files the games repo has that differ come in the same commit. A
    /// theme with no pose run in its source is filled in the home alone,
    /// and the output says so. A home with no run folder of the theme is
    /// made from the source's first.
    RecipeFill {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// Write the recipes into the poses' records. Without it, a list
        /// only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src
        /// in the games checkout.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Write down the decision that approved poses' pictures stay as they
    /// are: for each CELL, a [kept] table in the pose's record
    /// (poses/CELL.toml of the pose run the theme's source folder keeps in
    /// the games checkout, GAME/themes/THEME-src/pose-run, and the same in
    /// the run folder in the home so the pose editor shows it; for a theme
    /// with no pose run in its source, the home's alone, and the output
    /// says so) with who decided, the
    /// day, why, the sha256 of the approved picture it is about, and what
    /// it was decided against: the pose it takes its look from with that
    /// pose's picked picture, and the prompt layers its picture is made
    /// from by the sha256 of their words now. gp theme catalogue, gp
    /// progress GAME/THEME and gp theme pose recipe-check then count the
    /// pose as kept as approved by decision: a recipe whose fields say
    /// unknown is done, and a picture stale only by what the decision was
    /// made against is not stale. The decision counts only while what it
    /// names is still so: the pose approved with another picture, its
    /// look's pose picking another picture, or one of those layers' words
    /// changing ends it, and the pose is counted as before, with the
    /// change named. Every pose is checked before anything is written,
    /// and when one is refused nothing is written, each refusal is listed
    /// and the exit is 1: a pose with no record, one that is not
    /// approved, one named twice, and one whose decision already stands.
    /// A decision that no longer counts is replaced. --remove takes the
    /// decision out of each pose's record instead, in both places, and
    /// out of the home's alone when the source keeps none for the same
    /// picked picture. A decision reaches the source only through this
    /// command's commit: no approval carries a [kept] table the source's
    /// record lacks. Without --write it
    /// writes nothing: it lists what it would write. The decision is the
    /// owner's, so from a tool --write needs the person's yes. No call is
    /// made and no picture is touched. After --write the records changed
    /// in the games checkout are committed there by path and the output
    /// names the commit (nothing is pushed); the run's whole files the
    /// games repo has that differ from the home's come in the same commit.
    /// --write is refused when no
    /// games checkout is found, unless the theme has no pose run in its
    /// source. A home with no run folder of the theme is made from the
    /// source's first, and the output says so.
    Keep {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The poses: cells of the theme's sheet (R01).
        #[arg(value_name = "CELL", required = true, num_args = 1..)]
        cells: Vec<String>,
        /// Why the approved picture stays, in words: the record's
        /// `kept.why`.
        #[arg(long, value_name = "WORDS", conflicts_with = "remove")]
        why: Option<String>,
        /// Who decided, a word (default: owner).
        #[arg(long, value_name = "NAME", conflicts_with = "remove")]
        by: Option<String>,
        /// The day of the decision, as YYYY-MM-DD (default: today, UTC).
        /// `--at` is the same flag, as gp theme element keep names it.
        #[arg(
            long,
            visible_alias = "at",
            value_name = "YYYY-MM-DD",
            conflicts_with = "remove"
        )]
        date: Option<String>,
        /// Take the decision out of the poses' records, in place of
        /// writing one.
        #[arg(long)]
        remove: bool,
        /// Write the poses' records. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src
        /// in the games checkout.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Make the theme's run one store (GitHub issue 141): copy the text of
    /// its run folder in the home ($GP_HOME/work/theme-runs/GAME/THEME:
    /// the pose records, the candidates' lines, each pose's references and
    /// frame, the characters, the prompt layers, the ledger, the plan and
    /// the sheets' manifest) into the pose run the theme's source folder
    /// keeps in the games checkout (GAME/themes/THEME-src/pose-run), with
    /// each picture a person ruled on (a pose's picked picture, a picture
    /// of a verdict given with words) as kept/SHA.png, and link the run to
    /// it. From then on every command and the pose editor read and write
    /// that text in the games checkout, and a commit there lands it; an
    /// approval in the pose editor is a commit of its own. The other
    /// candidates' pictures stay in the home. A file the source lacks is
    /// copied, a file of lines (.jsonl) is the longer when one is the
    /// start of the other, and any other difference is listed and nothing
    /// is written, for a person to join the two; with --take-newer such a
    /// file is the newer of the two: the home's by when it was last
    /// written, the source's by its last commit (or when it was last
    /// written, with changes not committed), and the output names each
    /// and the side taken. Git keeps the source's either way. The home's files are
    /// left where they are: the output lists those nothing reads once the
    /// run is linked. Without --write it writes nothing. No call is made.
    Move {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// Copy and link. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// Decide each file that differs by the newer of the two.
        #[arg(long)]
        take_newer: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src
        /// in the games checkout.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Hold a theme run's ledger to its poses' candidates files (GitHub
    /// issue 177): every paid call of a pose that ended (gp theme generate,
    /// the pose editor's GENERATE and REMAKE, gp theme pose make and edit)
    /// is named by a line of its pose's candidates, a picture made or a
    /// refusal or failure with the service's code and reason. Says the
    /// count of finished calls, candidates and refusals, each call no line
    /// names and each line of a call the ledger has not finished. Exits 1
    /// when the count does not hold. Writes nothing.
    Calls {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Write the candidates' lines a theme run's ledger says are owed
    /// (GitHub issue 177): for each picture a pose's call downloaded, its
    /// line gets the call, attempt, origin and outcome when it lacks them,
    /// or is added when there is none (marked pruned when the run no longer
    /// has the picture); for each call that ended with no picture, a line
    /// with its code and reason. No line is taken away and no word of one
    /// changes. Without --write it writes nothing: it lists what it would
    /// write. No call is made.
    Backfill {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// Write the lines. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// A copy of the theme's run folder to write in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Make again, from your own ROM, each picture of the original the
    /// poses' records name, and prove it by hash. A record names the
    /// references its calls sent by sha256; the one tagged `orig` is the
    /// original's own sprite for the pose, enlarged on flat magenta, and
    /// `outline` is its silhouette. A picture of the original is never
    /// kept in a repo, so a copy of a run in a theme's source has the
    /// records and no such picture. Each is drawn again by the steps `gp
    /// theme generate --enhance` drew it with, and the sha256 of what was
    /// made is compared with the record's. A line for each: made and equal
    /// (with how), made and different (both hashes and sizes), or cannot be
    /// made (with why: no ROM, no cell in the run's sheets). A call writes
    /// what made its pair in poses/CELL.origs.jsonl. The line is written
    /// when the pair is made, before the call is sent, so a dry run and a
    /// call that fails leave a line too: it says how a pair is made and
    /// claims no call. A record from before has no such line, so the few values gp has used are tried in turn
    /// and the line says which matched. The records are read from the
    /// home's run, else from GAME/themes/THEME-src/pose-run in the games
    /// checkout. Without --write it writes nothing. With --write, each
    /// equal picture missing in the home's run goes into its kept/SHA.png;
    /// nothing is ever written anywhere else, a picture whose bytes are not
    /// the record's is refused, and so is a home run inside a repository
    /// or under a theme's -src folder. Exits 1 when a picture is different
    /// or cannot be made. No call is made.
    /// Richer guides for a pose's call than its flat outline (GitHub issue
    /// 203), from its original frame: @lines, where its colour regions
    /// meet, and @parts, each part in a flat colour of its own. Without
    /// --write a dry run: it prints the call the pose's next GENERATE
    /// would make with them and writes the guide pictures to look at
    /// (-o DIR). With --write the guides go on the pose's references and
    /// its words. No call is made.
    Guide(crate::theme_pose_guide::GuideArgs),
    Refs {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The poses: cells of the theme's sheet (R01). None for every
        /// pose with a record.
        #[arg(value_name = "CELL")]
        cells: Vec<String>,
        /// Put each equal picture missing in the home's run into its
        /// kept folder. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// A copy of the theme's run folder to read the records from.
        /// --write still writes to the home's run alone.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The folder `gp theme look sheet` wrote, for each picture's
        /// colours (default: the one the run's last call named, then
        /// $GP_HOME/work/theme-kits/MODEL/board).
        #[arg(long, value_name = "DIR")]
        sheet: Option<PathBuf>,
        /// The theme folder whose cut rules the pieces are drawn through
        /// (default: the one the run's last call named, then the theme in
        /// the games checkout, then none).
        #[arg(long, value_name = "DIR")]
        rules: Option<PathBuf>,
        /// Your romset of the game (default: one under $GP_ROM_DIR the
        /// game accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Make every pose of one new character of a theme, one paid call a
    /// pose. Every pose sends the original and its outline (`@orig`,
    /// `@outline`), and the character's words keep his poses one
    /// character. A third picture, `@look`, goes with a pose when the
    /// character keeps a look (a --look-first run, or gp theme pose hint
    /// --keep, keeps one) or when --look CELL names a pose: that pose's
    /// picture (its picked picture, else its newest candidate), or, where
    /// the theme's `look_sheet` is on, a hint sheet made from it. With no
    /// look kept and no --look, a pose sends `@orig` and `@outline` alone.
    /// A --look-first run makes its first pose with `@orig` and `@outline`
    /// alone, keeps its picture as the look, and sends that look with
    /// every other pose of the spec.
    /// SPEC is a JSON file, one object of cells: {"CELL": {"pose": "Pose
    /// and expression, as in @orig: ...", "extra": "...", "game_draws":
    /// "...", "off": ["..."], "scene": "...", "hint": "..."}}. Only `pose`
    /// is required, and a field left out is empty. `hint` is the form of
    /// the hint sheet a pose's `@look` is, where the theme sends one
    /// (look_sheet): figure, head or colours. With none, a pose whose
    /// figure is small in a wide frame gets colours (the run's sheets
    /// list the cell in two parts or more and its size is wider than
    /// tall: a guest beside the glass he catches), since a model sent
    /// the whole figure draws that pose too large and cuts its head;
    /// every other pose gets the character's form, else the theme's. A
    /// form a pose has for itself is kept in its own references, so the
    /// pose editor's GENERATE sends the same sheet later. The dry run
    /// prints each pose's form.
    /// --look-first CELL makes the whole character in one run that can
    /// be run again: CELL first with no look, then its new picture is
    /// its pick and the character's kept look (the hint sheet's form
    /// figure where he says none), then every other pose of the spec
    /// with it as `@look`. Before CELL is made the character's kept look
    /// is taken off. With --redo so are his look features (unless
    /// --look-features gives some) and the look that other poses' own
    /// references take from CELL; without --redo such a pose refuses the
    /// run, as the pose editor refuses to make a look anchor again. In a
    /// --look-first run --describe is not saved as the character's
    /// description, which ends empty: its words go only with CELL and
    /// with each pose whose hint is colours, as that pose's own wording
    /// of the character part, since those have no figure to go by.
    /// In a --look-first run every pose sends the original, its outline
    /// and the look, and nothing else. A pose whose own references keep
    /// more from older work (a face picture, its own picture, another
    /// pose's original, the run's pictures) refuses the run, and with
    /// --redo the run takes them off; the plan names them cell by cell
    /// and the credits count what is sent. A pose's own wording of a
    /// shared part (its record's replace, from older work) stays and is
    /// sent in the theme's place: the plan names the parts cell by cell,
    /// and --drop-replaced takes them off so the theme's layers say them.
    /// --first-only stops when CELL is made and kept, so the owner can
    /// look at it before the rest is paid for; --rest-only (or a spec
    /// without CELL) then makes the others from the kept look, with the
    /// words CELL was made with when no --describe is given.
    /// It first plans in memory: for each
    /// cell the record the pose editor's own-parts route would write, the
    /// references, and the prompt composed from the theme's layers with
    /// --describe and --look-features as the character's. The whole run
    /// is refused, before anything is written or paid, when a cell is
    /// approved, is being made, is not in the run's sheets, names a
    /// reference it does not send, has a prompt over the model's limit,
    /// or would send references that are not exactly the rule's; when the
    /// theme keeps no such character and no --describe is given; and when
    /// --look names a cell of the spec or a pose with no candidate. A
    /// character whose sprite codes the board shows in several colour
    /// banks shares them with other things, and a plain fit of his pose
    /// would replace every bank's picture: give --bank K once, the bank
    /// the game draws him in, and it is kept on his layer. A pose with
    /// several banks and none said is refused too, unless the theme
    /// already draws it or another pose of his under one.
    /// --dry-run stops there: it prints each cell's references, its
    /// prompt's length and its credits and the whole prompt of the first
    /// cell, writes nothing, sends nothing, and does not ask gp serve
    /// whether a pose is being made. With --json each cell carries its
    /// whole prompt. A --look-first dry run plans both steps and says
    /// which has the problems: the first pose can be made with
    /// --first-only while the others still have some. Without --dry-run it is paid. It
    /// needs --yes, or a person's yes at a terminal, as gp theme generate
    /// does, and a gp serve running for the home: the calls are made by
    /// that gp serve through the pose editor's GENERATE, since it keeps
    /// the table of poses being made and the run folder's lock. It writes
    /// the character's layers and each pose's own parts and references in
    /// the home's run folder, reads each pose back from gp serve and
    /// holds it against the plan, then makes the poses four at a time and
    /// prints for each its state, the new candidate's sha256, its round
    /// and its outline score. It approves nothing. It ends with the next
    /// steps: gp theme pose sheet, the owner's look at the sheet, then
    /// gp theme pose approve with the cells they approved, which fits
    /// each pose into the theme and lands it with --land --commit.
    Make {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The character's name, as the theme's prompt layers keep it.
        #[arg(
            long,
            value_name = "NAME",
            required_unless_present = "actor",
            default_value = ""
        )]
        character: String,
        /// The actor the poses are made for, in place of --character
        /// (GitHub issue 169): its identity is the character, and a cell
        /// whose picture draws a sprite that is not the actor's is a
        /// problem, so a pose can't land in another actor's bank. Its
        /// record is GAME/themes/THEME-src/actors/NAME.toml.
        #[arg(long, value_name = "NAME", conflicts_with = "character")]
        actor: Option<String>,
        /// What the character is, features and colours, in a sentence or
        /// two with nothing of a pose: saved as the character's layer.
        /// Needed for a character the theme does not keep yet; "" takes
        /// a kept description off. With --look-first it is not saved:
        /// the description ends empty, and the words go with the first
        /// pose and with each pose whose hint is colours.
        #[arg(long, value_name = "WORDS")]
        describe: Option<String>,
        /// The JSON file of the cells and their pose sentences.
        #[arg(long, value_name = "FILE")]
        spec: PathBuf,
        /// What the look sentence names of the character, a short list
        /// such as "hat, face, colours": saved as the layer
        /// character:NAME:look_features when new or changed. It is sent
        /// only with a look. "" takes a kept list off.
        #[arg(long, value_name = "WORDS")]
        look_features: Option<String>,
        /// A pose of the character, not in the spec, whose picture every
        /// pose of the spec sends as `@look`: its picked picture, else
        /// its newest candidate.
        #[arg(long, value_name = "CELL")]
        look: Option<String>,
        /// The scene of the poses, for a theme that keeps several (a
        /// cell's own `scene` in the spec comes first).
        #[arg(long, value_name = "NAME")]
        scene: Option<String>,
        /// The colour bank the game draws the character in, 0 to 3, for a
        /// character whose sprite codes are drawn in other banks for
        /// other things. Kept on his layer; his poses are fitted under it
        /// by APPROVE, and the plan names it on each pose's line.
        #[arg(long, value_name = "K")]
        bank: Option<u8>,
        /// The flat colour his poses are sent and drawn on, in magenta's
        /// place: magenta, green, blue, cyan or yellow. For a character
        /// whose own colours are near magenta (a purple or pink one), so
        /// the fit's cut takes none of him for ground. Kept on his layer;
        /// it is the word that goes where the theme's words say
        /// `{ground}`. GitHub issue 223. With none given and none kept,
        /// --dry-run names the ground farthest from the colours of his
        /// originals.
        #[arg(long, value_name = "NAME")]
        ground: Option<String>,
        /// Make approved poses of the spec again. Each is opened as the
        /// editor's UNLOCK opens it: its history and the theme's picture
        /// stay until the owner approves another. Only on the owner's
        /// word: an approved pose is their pick. With --look-first it
        /// also takes off what a remake of the character trips on: his
        /// look features, the look other poses name CELL as, and each
        /// reference a pose of the spec keeps beyond the original, its
        /// outline and the look.
        #[arg(long)]
        redo: bool,
        /// The whole character in one run: make CELL of the spec first,
        /// keep its picture as the character's look, then make every
        /// other pose of the spec with it as `@look` (its hint sheet when
        /// the theme's `look_sheet` is on). If CELL's call fails, nothing
        /// else is made. A spec without CELL goes on from the look an
        /// earlier run kept, as --rest-only does.
        #[arg(long, value_name = "CELL", conflicts_with = "look")]
        look_first: Option<String>,
        /// With --look-first: make CELL, keep it as the look and stop,
        /// so the owner can look at it before the others are paid for.
        #[arg(long, requires = "look_first", conflicts_with = "rest_only")]
        first_only: bool,
        /// With --look-first: leave CELL as an earlier run made and kept
        /// it, and make the other poses of the spec.
        #[arg(long, requires = "look_first")]
        rest_only: bool,
        /// With --look-first: take off each pose's own wording of a
        /// shared part (its record's replace, kept from older work), so
        /// the theme's layers say that part. Without it such wording
        /// stays and the plan names it.
        #[arg(long, requires = "look_first")]
        drop_replaced: bool,
        /// Print the plan and the first prompt; write and send nothing.
        #[arg(long)]
        dry_run: bool,
        /// The person paying agreed to the cost the dry run printed.
        #[arg(long)]
        yes: bool,
    },
    /// Give a run's sheets a cell for each colour bank the board draws a
    /// figure's sprite codes in, so every character the game draws with
    /// one set of codes can be worked on. Without --write it lists what it
    /// would do and writes nothing. A cell that is there keeps its name,
    /// its record, its candidates and its kept pictures, and its parts
    /// take its bank (sprite-NAME is sprite-NAME@K): the bank its
    /// character or its fit says, else the bank the game shows it in most,
    /// which its original was cut in. Each other bank gets a new cell in a
    /// new sheet, a copy with its parts in that bank and the bank in its
    /// name, so the pose editor lists it as its own character. A pose
    /// approved and fitted with no bank is left as it is. gp theme fit
    /// --large then writes each cell's picture under its own pic NAME@K
    /// line. The list names every cell and part it renames. A second run
    /// finds nothing to do. It changes sheets/sheets.json in the run
    /// folder: in the games checkout for a run linked to its source (gp
    /// theme pose move), where a commit lands it. No call is made.
    Banks {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// Write the sheets; without it, a list only.
        #[arg(long)]
        write: bool,
        /// A copy of the theme's run folder to work on in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Give a run's sheets a cell for each picture the game's kit has a
    /// cell for now and the run has none: a sprite code a later recorded
    /// play first showed (a guest turned to watch the show). FROM is a
    /// folder of fresh sheets, written by gp theme sheet GAME --style
    /// NAME -o FROM outside any repo. Each cell of FROM whose pictures no
    /// cell of the run stands for is added in a new sheet after the
    /// run's own, with a new name; every cell that is there keeps its
    /// name, its record and its pictures. Without --write it lists what
    /// it would add and writes nothing. A second run finds nothing to
    /// do. It changes sheets/sheets.json in the run folder. No call is
    /// made.
    Codes {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The folder of fresh sheets (its sheets.json and grids).
        #[arg(long, value_name = "DIR")]
        from: PathBuf,
        /// Only cells of this slot of the kit (entity.customer). Repeat
        /// it for each. Without one, every slot's.
        #[arg(long, value_name = "SLOT")]
        slot: Vec<String>,
        /// Write the sheets; without it, a list only.
        #[arg(long)]
        write: bool,
        /// A copy of the theme's run folder to work on in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Give a run's sheets one cell for a part of a sprite: the boxes of
    /// a sprite the game draws a second thing in (a figure's arm and the
    /// lever it holds), which a theme hides with cut rules and draws
    /// apart. Without --write it says what it would add and writes
    /// nothing. The new cell is a copy of --like, a cell of one picture
    /// of the same size, in a new sheet of its own, with that cell's slot
    /// and box; every other cell keeps its name, its record and its
    /// pictures. Its original is the sprite with all outside the boxes
    /// cleared, cut from the game through cut rules that hide the rest,
    /// which the line of what made it keeps, so gp theme pose refs makes
    /// it again and proves it by hash. It opens in the pose editor and
    /// takes gp theme pose make as any cell. APPROVE of it keeps the pick
    /// in the pose's record and fits nothing into the theme, and gp theme
    /// fit --large leaves it: an element record takes the pick as
    /// pose:CELL@SHA and builds the file the theme lays over the sprite.
    /// A second run finds nothing to do. No call is made.
    Part {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The sprite's picture, sprite-NAME-CODE, with no colour bank.
        #[arg(long, value_name = "NAME")]
        sprite: String,
        /// A cell of one picture of the sprite's size the new cell is a
        /// copy of: it gives the slot and the box in the grid.
        #[arg(long, value_name = "CELL")]
        like: String,
        /// A box of the sprite that is the part's, X0,Y0,X1,Y1 in the
        /// game's pixels with both corners inside, as a cut rule's box=.
        /// Repeat it for each. Without one, the boxes of the theme's own
        /// cut rules for the sprite (# fit-cut recolor NAME box=...).
        #[arg(long = "box", value_name = "X0,Y0,X1,Y1")]
        boxes: Vec<String>,
        /// The cell's label, what it is in plain words.
        #[arg(long, value_name = "WORDS")]
        label: Option<String>,
        /// The cell's pose words.
        #[arg(long, value_name = "WORDS")]
        pose: Option<String>,
        /// Write the sheets; without it, words only.
        #[arg(long)]
        write: bool,
        /// A copy of the theme's run folder to work on in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Enter the approvals the owner gave for poses they were shown. The
    /// command decides nothing and needs the owner's word for every CELL:
    /// it enters approvals, as the pose editor's APPROVE does when the
    /// owner presses it. Each CELL is approved with its newest candidate
    /// whose picture is there, and CELL=SHAPREFIX with the one candidate
    /// whose sha256 starts so (4 characters or more). All are resolved
    /// first: a cell with no candidate, a prefix that names none or
    /// several, or a cell named twice refuses the call with nothing
    /// approved. Then each is approved in the order given through the
    /// running gp serve's approve route, which pastes the picture, fits
    /// it into the theme, records the pick and makes a patch for the
    /// games checkout. It needs a gp serve running for the home and stops
    /// before approving when none runs. A pose approved with that picture
    /// already is left as it is, and the first approval that fails stops
    /// the run. It prints each cell, its sha256 and what happened, then
    /// the patch that carries every approval of the call (a later
    /// approval's patch holds the earlier ones; where one does not, the
    /// patches in the order to apply). With --land the patch is applied
    /// in the games checkout with git apply --index, after git's own
    /// check of it; a checkout with staged changes refuses the call
    /// before any approval. With --land --commit MESSAGE it is committed
    /// there. Nothing is ever pushed: the push command is printed.
    Approve {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// Each pose the owner approved: CELL for its newest candidate,
        /// or CELL=SHAPREFIX for the candidate the owner named.
        #[arg(required = true, value_name = "CELL[=SHAPREFIX]")]
        cells: Vec<String>,
        /// Apply the approvals' patch in the games checkout (git apply
        /// --index). Refused when the checkout has staged changes.
        #[arg(long)]
        land: bool,
        /// With --land: commit the applied patch in the games checkout
        /// with this message. It does not push.
        #[arg(long, value_name = "MESSAGE", requires = "land")]
        commit: Option<String>,
        /// The owner's verdict given in chat: the picture of the pose they
        /// were shown and approved, CELL=SHAPREFIX. With it, every pose
        /// named needs one, and an approval whose candidate is not the
        /// picture the owner was shown is refused with nothing approved;
        /// each approval entered keeps a line in RUN/verdicts.jsonl with
        /// `shown` (the picture and where).
        #[arg(long, value_name = "CELL=SHAPREFIX")]
        verdict: Vec<String>,
        /// With --verdict: where the owner was shown the pictures (the
        /// pending page, a sheet's path); chat when not said.
        #[arg(long, value_name = "WHERE", requires = "verdict")]
        shown: Option<String>,
        /// With --verdict: the owner's words, as they gave them.
        #[arg(long, value_name = "WORDS", requires = "verdict")]
        words: Option<String>,
        /// List each pose with the candidate it would approve; approve
        /// and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Take the approval off poses, as the owner said: the opposite of
    /// approve. It decides nothing and needs the owner's word, given with
    /// --why. Every CELL is checked first: one that is not approved, that
    /// the run keeps no record of, named twice, or with a paid make in
    /// flight (poses/CELL.making.json saying making, under 30 minutes old)
    /// refuses the call with nothing written. The record in the home's run
    /// folder gets approved = false and an [unapproved] table with who,
    /// when, why and the picture; the picked picture, the approved prompt,
    /// references and recipe, [kept] and every candidate stay. A line goes
    /// to the run's verdicts.jsonl, so the pending page shows the picture
    /// sent back with the why and no APPROVE. The theme's pictures are not
    /// changed: the output names every art.txt line of the page's copy of
    /// the theme and of the games checkout's that draws the pose, and warns
    /// for each that still draws its fitted picture, to change by hand.
    /// With --land the same is written into the record the theme's source
    /// keeps in the games checkout and staged by path; with --commit
    /// MESSAGE committed by path. A checkout with staged changes refuses
    /// it. A pose taken off before without --land is landed alone. Nothing
    /// is pushed.
    Unapprove {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// The poses whose approval the owner took off.
        #[arg(required = true, value_name = "CELL")]
        cells: Vec<String>,
        /// Why, in the owner's words: kept in the record and the verdict.
        #[arg(long, value_name = "WORDS", required = true)]
        why: String,
        /// Write the change into the theme's source in the games checkout
        /// and stage it by path. Refused when the checkout has staged
        /// changes.
        #[arg(long)]
        land: bool,
        /// With --land: commit the records there, by path, with this
        /// message. It does not push.
        #[arg(long, value_name = "MESSAGE", requires = "land")]
        commit: Option<String>,
        /// Say what it would change and what the theme draws; write
        /// nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Write the hint sheet a pose's picked picture makes: its whole
    /// figure on the pose's own ground (magenta, or its character's
    /// `ground`), large, over eight swatches of its main colours. It is
    /// what goes as `@look` to the poses that name this pose as their look
    /// when the theme's prompts/theme.toml says `look_sheet = true`, in
    /// place of the picked picture as it is. Look at it before you choose
    /// a character's look: the model copies the sheet's edge, colours,
    /// eyes and expression alike, so cut it from his cleanest pose with a
    /// plain expression (GitHub issues 220 and 222). Nothing is sent and
    /// nothing in the run is written.
    Hint {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// The pose whose picked picture the sheet is cut from.
        cell: String,
        /// The picture to write, a PNG.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
        /// What it shows above the swatches: figure, head or colours. With
        /// none, the theme's own (`look_sheet_form`), else figure.
        #[arg(long, value_name = "FORM")]
        form: Option<String>,
        /// Keep this pose as its character's look: every other pose of the
        /// character then sends it as `@look`, unless the pose names a
        /// look of its own or has taken its look off. No call is made.
        #[arg(long, conflicts_with = "drop")]
        keep: bool,
        /// Take the character's kept look off again.
        #[arg(long)]
        drop: bool,
        /// The run folder, when it is not the home's.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Draw one picture of poses for a person's picks: for each CELL a
    /// column with its original on top, its newest candidate under it,
    /// both large, and under those the candidate at the game's size,
    /// three times enlarged, all on the flat magenta the pictures use. A
    /// line over each column says the cell, the candidate's round and its
    /// outline score. With --all a column for every candidate whose
    /// picture is there. With --character and no CELL, every pose whose
    /// record names the character; the name is the sheet's first line. A
    /// pose with no candidate keeps its column, with the original alone.
    /// A pose that was never made has no original kept: it is cut now
    /// from the pose's cell of the sheets, as the pose editor cuts it, and
    /// kept in the run folder where a first call would keep it. Beyond
    /// that it reads the run folder and writes only FILE. No call is
    /// made. With --banks it draws no candidate: each pose's original
    /// once for each colour bank the board shows its first picture in,
    /// under BANK K, and OWN on the bank the pose is made in. The game
    /// draws one set of sprite codes as several characters by colour
    /// bank, so this is how a person tells them apart and picks one
    /// character's bank before any call is paid for. Those pictures are
    /// cut into the run's pieces folder.
    Sheet {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The poses: cells of the theme's sheet (Y01).
        #[arg(value_name = "CELL")]
        cells: Vec<String>,
        /// The picture to write, a PNG.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
        /// The character: the sheet's first line, and with no CELL the
        /// poses whose record names it.
        #[arg(long, value_name = "NAME")]
        character: Option<String>,
        /// A column for every candidate of each pose, the oldest first.
        #[arg(long)]
        all: bool,
        /// The originals alone: each pose's original once for each colour
        /// bank the board shows it in, cut now, with no candidate needed.
        #[arg(long, conflicts_with = "all")]
        banks: bool,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
}

/// Who decided, when `--by` names no one.
const KEEP_BY: &str = "owner";

/// Today's date, UTC, as a record's `kept.at` writes a day.
fn today() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    crate::theme_catalogue::when(ms)[..10].to_owned()
}

fn poses_decisions(n: usize) -> String {
    if n == 1 {
        "1 pose's decision".to_owned()
    } else {
        format!("{n} poses' decisions")
    }
}

/// What `gp theme pose keep` says of the poses it marked, or would.
fn keep_text(all: &[pose::Keeping], remove: bool, write: bool) -> String {
    let short = |s: &str| gp_mcp::pose::sha12(s).to_owned();
    let mut t = String::new();
    for k in all {
        if remove {
            t.push_str(&format!(
                "{} back {}'s decision that its approved picture {} stays, {}\n",
                if write { "took" } else { "would take" },
                k.cell,
                short(&k.kept.picture),
                k.kept.words()
            ));
            continue;
        }
        t.push_str(&format!(
            "{} {}: its approved picture {} kept as approved, {}\n",
            if write { "marked" } else { "would mark" },
            k.cell,
            short(&k.kept.picture),
            k.kept.words()
        ));
        let against = k.kept.against();
        t.push_str(&if against.is_empty() {
            "  decided against: no look and no prompt layer\n".to_owned()
        } else {
            format!("  decided against: {against}\n")
        });
        if let Some(was) = &k.replaced {
            t.push_str(&format!(
                "  in place of the decision {}, which no longer counted\n",
                was.words()
            ));
        }
    }
    let n = poses_decisions(all.len());
    t.push_str(&match (remove, write) {
        (false, true) => format!("{n} written\n"),
        (true, true) => format!("{n} taken back\n"),
        (false, false) => {
            format!("{n} would be written; nothing was written: give --write\n")
        }
        (true, false) => {
            format!("{n} would be taken back; nothing was written: give --write\n")
        }
    });
    t
}

/// The run folder a command reads: the copy named, else the home's.
fn run_of(paths: &Paths, game: &str, theme: &str, copy: Option<&PathBuf>) -> Result<PathBuf> {
    let run = copy
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    Ok(run)
}

/// The theme's source folder: the one named, else GAME/themes/THEME-src
/// in the games checkout, when one is found.
pub fn src_of(game: &str, theme: &str, named: Option<&PathBuf>) -> Option<PathBuf> {
    named.cloned().or_else(|| {
        let games = crate::theme_template::games_root()?;
        Some(
            games
                .join(pose::safe(game))
                .join("themes")
                .join(format!("{}-src", pose::safe(theme))),
        )
    })
}

/// Makes the home's run folder of a theme from the pose run its source
/// keeps, when the home has none (gp_mcp::pose::seed_home; GitHub issue
/// 129). None when nothing was made, which is every call but the first on
/// a machine that never made the theme's poses.
pub fn seeded(
    paths: &Paths,
    game: &str,
    theme: &str,
    src: Option<&PathBuf>,
) -> Option<pose::Seeded> {
    let src = src_of(game, theme, src)?;
    pose::seed_home(
        &pose::run_dir(&paths.home, game, theme),
        &pose::source_run(&src),
    )
    .ok()
    .filter(pose::Seeded::made)
}

/// An outcome that says, once, that the home was made from the source.
fn with_seed(mut o: Outcome, seeded: Option<pose::Seeded>) -> Outcome {
    if let Some(s) = seeded {
        if !o.text.is_empty() && !o.text.ends_with('\n') {
            o.text.push('\n');
        }
        o.text.push_str(&s.words());
        o.text.push('\n');
        o.json["seeded"] = json!(s);
    }
    o
}

/// The command that lands the change to `files` (paths from the top of
/// the games checkout `root`) as a commit there (a commit lands it;
/// GitHub issue 195).
pub(crate) fn commit_line(root: &std::path::Path, files: &[String], message: &str) -> String {
    let mut line = format!(
        "git -C {} commit -m {} --",
        quoted(&root.to_string_lossy()),
        quoted(message)
    );
    for f in files {
        line.push(' ');
        line.push_str(&quoted(f));
    }
    line
}

/// Where a command that writes approved poses' records works.
struct Place {
    /// The run folder whose records are read and written: the theme's
    /// source's pose run, else the home's.
    run: PathBuf,
    /// The home's run folder, when `run` is the source's and the home has
    /// one: its records are kept the same and it is read for what the
    /// source does not record.
    home: Option<PathBuf>,
    /// `source` or `home` (crate::theme_catalogue::PLACE_SOURCE).
    place: &'static str,
    /// Why the home was written alone, when it was.
    home_only: String,
}

/// The place `gp theme pose keep` and `recipe-fill` write (GitHub issue
/// 129): the pose run in the theme's source folder when the theme has
/// one, with the home's run folder beside it; else the home's alone.
fn place_of(
    paths: &Paths,
    game: &str,
    theme: &str,
    src: Option<&PathBuf>,
    write: bool,
) -> Result<Place> {
    let home = pose::run_dir(&paths.home, game, theme);
    let home_there = std::fs::exists(&home).unwrap_or(false);
    let src = src_of(game, theme, src);
    if let Some(src) = src.as_ref().filter(|s| pose::has_source_run(s)) {
        // A run linked to the source has one copy of its records.
        let linked = pose::linked_source(&home).is_some();
        return Ok(Place {
            run: pose::source_run(src),
            home: (home_there && !linked).then_some(home),
            place: crate::theme_catalogue::PLACE_SOURCE,
            home_only: String::new(),
        });
    }
    if !home_there {
        bail!("{} is not there: no run of that theme", home.display());
    }
    // With no checkout found nothing says whether the theme's source
    // keeps a pose run, and a write in the home alone would be a decision
    // the truth does not have.
    if write && src.is_none() {
        bail!(
            "no games checkout was found, so the theme's source was not looked for and nothing was written: run it in the games checkout, set GP_GAMES_DIR, or give --src"
        );
    }
    let home_only = match &src {
        Some(src) => format!(
            "the theme's source keeps no pose run ({} is not there), so no pose of the theme has landed",
            pose::source_run(src).display()
        ),
        None => "no games checkout was found (run it there, set GP_GAMES_DIR, or give --src), so the theme's source was not looked for".to_owned(),
    };
    Ok(Place {
        run: home,
        home: None,
        place: crate::theme_catalogue::PLACE_HOME,
        home_only,
    })
}

/// What a write says of where it went, with the next step that lands it.
#[derive(Default)]
struct Landed {
    text: String,
    /// The records written in the home to match the source's.
    same_in_home: Vec<String>,
    /// The run's whole files written in the theme's source with them.
    files: Vec<String>,
    /// What differs and was not carried, each in a sentence.
    left: Vec<String>,
    /// The commit that landed the records in the games checkout.
    commit: Option<String>,
    /// The commands that land it when the commit was refused.
    next: Vec<String>,
}

/// A word a shell takes as one argument.
pub(crate) fn quoted(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-=:,@+".contains(&b))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The records of `cells` in `run` as their files stand, to put back
/// when a write that follows fails.
fn bytes_of(run: &std::path::Path, cells: &[String]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    cells
        .iter()
        .map(|c| {
            let f = pose::record_path(run, c);
            let b = std::fs::read(&f).ok();
            (f, b)
        })
        .collect()
}

/// Refuses, naming them, when a record of `cells` that a write in the
/// theme's source would change is modified or staged in its games
/// checkout already: [`landed`] commits the records by path, and the
/// person's own edits would go into gp's commit unseen. A write in the
/// home alone, or a source in no checkout, is never refused.
fn refuse_dirty(p: &Place, cells: &[String]) -> Result<()> {
    if p.place == crate::theme_catalogue::PLACE_HOME || cells.is_empty() {
        return Ok(());
    }
    let Ok(root) = crate::git::git(&p.run, &["rev-parse", "--show-toplevel"]) else {
        return Ok(());
    };
    let root = PathBuf::from(root.trim());
    let mut args = vec![
        "status".to_owned(),
        "--porcelain".to_owned(),
        "--untracked-files=no".to_owned(),
        "--".to_owned(),
    ];
    args.extend(
        cells
            .iter()
            .map(|c| pose::record_path(&p.run, c).to_string_lossy().into_owned()),
    );
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = crate::git::git(&root, &args).unwrap_or_default();
    let dirty: Vec<&str> = out
        .lines()
        .filter_map(|l| l.get(3..))
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    if dirty.is_empty() {
        return Ok(());
    }
    bail!(
        "nothing was written: {} in {} {} changes of its own not committed, which gp's commit of the records would take in unseen: commit or put back {} first",
        dirty.join(", "),
        root.display(),
        if dirty.len() == 1 { "has" } else { "have" },
        if dirty.len() == 1 { "it" } else { "them" }
    )
}

/// Keeps the home's records of `cells` the same as the source's in what
/// `set` copies, and lands the records written in the theme's source: a
/// commit of them by path in the games checkout, or the command that
/// commits them when git refuses. For a write in the home alone it says only
/// that.
/// `before` is the source's records as they were, which are put back when
/// the home's record cannot be written.
#[allow(clippy::too_many_arguments)]
fn landed(
    p: &Place,
    game: &str,
    theme: &str,
    cells: &[String],
    what: &str,
    before: &[(PathBuf, Option<Vec<u8>>)],
    set: &dyn Fn(&pose::Record, &mut pose::Record),
) -> Result<Landed> {
    let mut l = Landed::default();
    if p.place == crate::theme_catalogue::PLACE_HOME {
        l.text = format!(
            "written in the home's run folder alone, {}: {}. Nothing of it is in the games repo until an approval lands the pose\n",
            p.run.display(),
            p.home_only
        );
        return Ok(l);
    }
    if cells.is_empty() {
        return Ok(l);
    }
    l.text = format!(
        "written in the theme's source, {}\n",
        p.run.join("poses").display()
    );
    // The home's copy, so the pose editor shows what the source says.
    match &p.home {
        Some(home) => {
            let mut apart = Vec::new();
            for cell in cells {
                let Some(from) = pose::read(&p.run, cell) else {
                    continue;
                };
                let Some(mut to) = pose::read(home, cell) else {
                    apart.push(format!("{cell} (the home keeps no record of it)"));
                    continue;
                };
                if !to.approved || to.picked != from.picked {
                    apart.push(format!(
                        "{cell} (the home's record is of another picture or is not approved: work the source does not have)"
                    ));
                    continue;
                }
                set(&from, &mut to);
                if let Err(e) = pose::write(home, &to) {
                    // Both places or neither: the source goes back.
                    for (f, was) in before {
                        let _ = match was {
                            Some(b) => std::fs::write(f, b),
                            None => std::fs::remove_file(f),
                        };
                    }
                    bail!(
                        "the home's record of {cell} could not be written ({e}), so the records of the theme's source were put back as they were: nothing of this is written there"
                    );
                }
                l.same_in_home.push(cell.clone());
            }
            if !l.same_in_home.is_empty() {
                l.text.push_str(&format!(
                    "and the same in the home's run folder, {}: {}\n",
                    home.display(),
                    l.same_in_home.join(", ")
                ));
            }
            if !apart.is_empty() {
                l.text.push_str(&format!(
                    "left as it is in the home: {}\n",
                    apart.join("; ")
                ));
            }
        }
        None => l
            .text
            .push_str("the home has no run folder of the theme, so nothing was written there\n"),
    }
    // The landing: the records are files of the games repo.
    let files: Vec<PathBuf> = cells.iter().map(|c| pose::record_path(&p.run, c)).collect();
    let Ok(root) = crate::git::git(&p.run, &["rev-parse", "--show-toplevel"]) else {
        l.text
            .push_str("the theme's source is in no git checkout, so there is nothing to land\n");
        return Ok(l);
    };
    let root = PathBuf::from(root.trim());
    let whole = |f: &PathBuf| f.canonicalize().unwrap_or_else(|_| f.clone());
    let top = whole(&root);
    let rel_of = |f: &PathBuf| -> Option<String> {
        Some(
            whole(f)
                .strip_prefix(&top)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/"),
        )
    };
    let rels: Vec<String> = files.iter().filter_map(rel_of).collect();
    let mut args: Vec<&str> = gp_cli_kit::git::DIFF.to_vec();
    args.extend(["HEAD", "--"]);
    args.extend(rels.iter().map(String::as_str));
    let diff = gp_cli_kit::git::git_bytes(&root, &args).unwrap_or_default();
    if diff.iter().all(u8::is_ascii_whitespace) {
        l.text.push_str(
            "git shows no change to these records against the checkout's HEAD, so there is nothing to commit: a record git does not track yet comes in with its pose's approval\n",
        );
        return Ok(l);
    }
    // The files that differ from HEAD, which are the ones to commit.
    let mut names = vec!["diff", "--name-only", "--no-ext-diff", "HEAD", "--"];
    names.extend(rels.iter().map(String::as_str));
    let changed: Vec<String> = crate::git::git(&root, &names)
        .unwrap_or_default()
        .lines()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect();
    // A commit lands it, as an approval's landing does (GitHub issue 276):
    // by path, so nothing else staged in the checkout goes with it.
    let message = format!(
        "{game}: {theme}'s pose records, {what} of {}\n\n{} in themes/{theme}-src/pose-run/poses changed by gp theme pose {what}{}, and no file the game draws changes. Expect: {theme} in play draws what it drew before.",
        cells.join(", "),
        if cells.len() == 1 {
            "1 record"
        } else {
            "the records"
        },
        if l.files.is_empty() {
            String::new()
        } else {
            format!(
                ", with the run's whole files that differed from the home's ({})",
                l.files.join(", ")
            )
        }
    );
    let mut args = vec!["commit", "-q", "-m", &message, "--"];
    args.extend(changed.iter().map(String::as_str));
    match crate::git::git(&root, &args) {
        Ok(_) => {
            let sha = crate::git::git(&root, &["rev-parse", "--short", "HEAD"])?;
            let sha = sha.trim().to_owned();
            l.text.push_str(&format!(
                "committed {sha} in {}: {}. Nothing was pushed.\nThen gp clip check GAME --since HEAD~ there holds the game's screens to its scoreboard; these records change no picture the game draws.\n",
                root.display(),
                changed.join(", ")
            ));
            l.commit = Some(sha);
        }
        Err(e) => {
            l.next = vec![commit_line(&root, &changed, &message)];
            l.text.push_str(&format!(
                "the records are written, and the commit was refused ({e:#}); once what refused it is fixed, commit them:\n  {}\n",
                l.next[0]
            ));
        }
    }
    Ok(l)
}

/// What `gp theme pose recipe-check` says: a line for each approved pose.
pub fn check_text(all: &[pose::Checked]) -> String {
    let mut t = String::new();
    for c in all {
        if c.complete() {
            t.push_str(&format!("{}: recipe complete\n", c.cell));
        }
        if !c.unknown.is_empty() {
            t.push_str(&format!("{}: unknown: {}\n", c.cell, c.unknown.join(", ")));
        }
        for m in &c.missing {
            t.push_str(&format!("{}: no longer there: {m}\n", c.cell));
        }
        if let Some(k) = &c.kept {
            t.push_str(&format!("{}: kept as approved by decision, {k}\n", c.cell));
        }
        if let Some(k) = &c.kept_fallen {
            t.push_str(&format!("{}: {k}\n", c.cell));
        }
    }
    let whole = all.iter().filter(|c| c.complete()).count();
    let kept = all.iter().filter(|c| c.settled() && !c.complete()).count();
    t.push_str(&if all.is_empty() {
        "no approved pose in this run\n".to_owned()
    } else {
        format!(
            "{whole} of {} approved poses have a complete recipe{}\n",
            all.len(),
            if whole == all.len() {
                ""
            } else {
                "; gp theme pose recipe-fill fills what the run still records"
            }
        )
    });
    if kept > 0 {
        t.push_str(&format!(
            "{kept} more {} kept as approved by decision, and counted done: what {} lacks stays unknown\n",
            if kept == 1 { "is" } else { "are" },
            if kept == 1 {
                "its recipe"
            } else {
                "their recipes"
            }
        ));
    }
    t
}

/// What `gp theme pose recipe-fill` says: a line for each approved pose.
fn fill_text(all: &[pose::Filled], written: bool) -> String {
    let mut t = String::new();
    for f in all {
        let got = if f.filled.is_empty() {
            "nothing to fill".to_owned()
        } else {
            format!("filled {}", f.filled.join(", "))
        };
        let left = if f.unknown.is_empty() {
            "nothing unknown".to_owned()
        } else {
            format!("unknown: {}", f.unknown.join(", "))
        };
        t.push_str(&format!("{}: {got}; {left}\n", f.cell));
    }
    let n = all.iter().filter(|f| !f.filled.is_empty()).count();
    t.push_str(&if n == 0 {
        format!("nothing to fill in {} approved poses\n", all.len())
    } else if written {
        format!("{n} poses' recipes written\n")
    } else {
        format!("{n} poses' recipes would be filled; nothing was written: give --write\n")
    });
    t
}

/// What `gp theme pose show` says of a pose.
fn show_text(cell: &str, v: &serde_json::Value) -> String {
    let n = v["candidates"].as_array().map_or(0, Vec::len);
    let mut t = format!(
        "{cell}: {}, {n} candidate{}, model {}\n",
        if v["approved"] == true {
            "approved"
        } else {
            "not approved"
        },
        if n == 1 { "" } else { "s" },
        v["model"]
            .as_str()
            .filter(|m| !m.is_empty())
            .unwrap_or("not set"),
    );
    match v["approved_recipe_text"].as_str() {
        Some(r) => t.push_str(&format!("\nTHE RECIPE OF ITS APPROVED PICTURE\n{r}")),
        None if v["approved"] == true => t.push_str(
            "\nIts record keeps no recipe: it was approved before the recipe was kept. gp theme pose recipe-fill fills what the run still records.\n",
        ),
        None => t.push_str(&format!(
            "\nthe prompt its next call sends:\n{}\n",
            v["prompt"].as_str().unwrap_or("")
        )),
    }
    t
}

/// Bytes as a person reads them.
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

/// What a prune says: each candidate that goes with its pose, round and
/// size, each older one left because it is in use, and the sum.
pub fn prune_text(p: &pose::Prune) -> String {
    let short = |s: &str| gp_mcp::pose::sha12(s).to_owned();
    let mut t = String::new();
    for g in &p.goes {
        t.push_str(&format!(
            "{} round {} {} {}\n",
            g.cell,
            g.round,
            short(&g.sha256),
            size(g.bytes)
        ));
    }
    for u in &p.in_use {
        t.push_str(&format!(
            "{} round {} {} stays: {}\n",
            u.cell,
            u.round,
            short(&u.sha256),
            u.why
        ));
    }
    let n = p.goes.len();
    let pictures = if n == 1 { "picture" } else { "pictures" };
    t.push_str(&if n == 0 {
        format!(
            "nothing to prune: no approved pose of {} has an older candidate that isn't kept\n",
            p.approved
        )
    } else if p.written {
        format!(
            "{n} {pictures} of older candidates removed, {}; their lines stay, marked pruned\n",
            size(p.bytes)
        )
    } else {
        format!(
            "{n} {pictures} of older candidates would go, {}; nothing was written: give --write to take them away\n",
            size(p.bytes)
        )
    });
    t
}

/// What a prune that marked lines says of where they are (GitHub issue
/// 141): in the home's run folder, which is not linked to the theme's
/// source.
pub fn prune_home_only_words(game: &str, theme: &str) -> String {
    pose::home_only_words(game, theme)
}

/// `gp theme pose move`: the home's run folder of the theme copied into
/// the pose run its source keeps, and linked to it
/// (gp_mcp::pose::move_to_source). Exits 1 when files differ and nothing
/// was written.
fn move_run(
    paths: &Paths,
    game: &str,
    theme: &str,
    src: Option<&PathBuf>,
    write: bool,
    take_newer: bool,
) -> Result<Outcome> {
    let home = pose::run_dir(&paths.home, game, theme);
    let Some(src) = src_of(game, theme, src) else {
        bail!(
            "no games checkout was found, so the theme's source was not looked for and nothing was written: run it in the games checkout, set GP_GAMES_DIR, or give --src"
        );
    };
    if !src.is_dir() {
        bail!(
            "{} is not there: the theme has no source folder in the games checkout",
            src.display()
        );
    }
    let source = pose::source_run(&src);
    if let Some(at) = pose::linked_source(&home) {
        return Ok(Outcome::ok(
            json!({"linked": at, "written": false}),
            format!(
                "{} is linked already, to {}: it has one store, and nothing was written\n",
                home.display(),
                at.display()
            ),
        ));
    }
    if !home.is_dir() {
        bail!("{} is not there: no run of that theme", home.display());
    }
    let newer = |rel: &str| -> Option<bool> {
        let (h, s) = (home.join(rel), source.join(rel));
        let mtime = |f: &std::path::Path| {
            std::fs::metadata(f)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
        };
        let dir = s.parent()?;
        let name = s.file_name()?.to_str()?;
        let changed = crate::git::git(dir, &["status", "--porcelain", "--", name])
            .is_ok_and(|o| !o.trim().is_empty());
        let src_time = if changed {
            mtime(&s)
        } else {
            crate::git::git(dir, &["log", "-1", "--format=%ct", "--", name])
                .ok()
                .and_then(|o| o.trim().parse::<u64>().ok())
                .or_else(|| mtime(&s))
        };
        Some(mtime(&h)? > src_time?)
    };
    let m = if take_newer {
        pose::move_to_source_taking(&home, &source, write, &newer)
    } else {
        pose::move_to_source(&home, &source, write)
    }
    .map_err(|e| anyhow!(e))?;
    let mut text = m.words();
    text.push('\n');
    if !m.unused.is_empty() {
        text.push_str(&format!(
            "the home's files {} unused once the run is linked, below {}:\n",
            if m.written { "now" } else { "that would be" },
            home.display()
        ));
        for f in &m.unused {
            text.push_str(&format!("  {f}\n"));
        }
    }
    if m.written {
        text.push_str(&format!(
            "next: commit {} in the games checkout\n",
            source.display()
        ));
    } else if m.differs.is_empty() {
        text.push_str("nothing was written: give --write\n");
    }
    let mut o = Outcome::ok(json!(m), text);
    if !m.differs.is_empty() {
        o.exit = 1;
    }
    Ok(o)
}

pub fn run(cmd: &PoseCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        PoseCmd::Make {
            game,
            theme,
            character,
            actor,
            describe,
            look_features,
            spec,
            look,
            scene,
            bank,
            ground,
            redo,
            look_first,
            first_only,
            rest_only,
            drop_replaced,
            dry_run,
            yes,
        } => {
            let text = std::fs::read_to_string(spec)
                .map_err(|e| anyhow!("reading the spec {}: {e}", spec.display()))?;
            let spec = crate::theme_pose_make::spec_of(&text)?;
            let actors = match actor {
                Some(_) => crate::theme_actor::actors_of_run(&gp_mcp::pose::run_dir(
                    &paths.home,
                    game,
                    theme,
                )),
                None => Vec::new(),
            };
            let the_actor = match actor {
                Some(n) => Some(actors.iter().find(|a| &a.name == n).ok_or_else(|| {
                    anyhow!(
                        "the theme has no actor {n} (its record would be {game}/themes/{theme}-src/actors/{n}.toml): gp theme actor import {game} {theme} makes them"
                    )
                })?),
                None => None,
            };
            let who = match the_actor {
                Some(a) => a.identity.clone().ok_or_else(|| {
                    anyhow!(
                        "actor {} has no identity (no character of the prompt layers), so it has no poses to make",
                        a.name
                    )
                })?,
                None => character.clone(),
            };
            let make = crate::theme_pose_make::Make {
                game,
                theme,
                character: &who,
                describe: describe.as_deref(),
                look_features: look_features.as_deref(),
                spec: &spec,
                look: look.as_deref(),
                scene: scene.as_deref(),
                bank: *bank,
                ground: ground.as_deref(),
                redo: *redo,
                copy: None,
                board: None,
                look_first: look_first.as_deref(),
                stage: match (*first_only, *rest_only) {
                    (true, _) => crate::theme_pose_make::Stage::FirstOnly,
                    (_, true) => crate::theme_pose_make::Stage::RestOnly,
                    _ => crate::theme_pose_make::Stage::Whole,
                },
                phase: crate::theme_pose_make::Phase::Plain,
                drop_replaced: *drop_replaced,
                actor: the_actor,
                actors: &actors,
            };
            crate::theme_pose_make::run(paths, &make, *dry_run, *yes)
        }
        PoseCmd::Edit {
            game,
            theme,
            cell,
            element,
            from,
            boxes,
            parts,
            colours,
            mask,
            no_keep_ground,
            words,
            model,
            quality,
            count,
            palette,
            redo,
            no_snap,
            result,
            task,
            credits,
            preview,
            run,
            api,
            dry_run,
            yes,
        } => crate::theme_pose_edit::run(
            paths,
            &crate::theme_pose_edit::Edit {
                game,
                theme,
                cell,
                from: from.as_deref(),
                boxes,
                mask: mask.as_deref(),
                keep_ground: !*no_keep_ground,
                words,
                model,
                quality,
                count: *count,
                palette: palette.as_deref(),
                redo: *redo,
                snap: !*no_snap,
                parts,
                colours,
                element: *element,
                result: result.as_deref(),
                task: task.as_deref(),
                credits: *credits,
                preview: preview.as_deref(),
                run: run.as_ref(),
                api,
                poll_ms: 4000,
            },
            *dry_run,
            *yes,
        ),
        PoseCmd::Approve {
            game,
            theme,
            cells,
            land,
            commit,
            verdict,
            shown,
            words,
            dry_run,
        } => crate::theme_pose_approve::run(
            paths,
            &crate::theme_pose_approve::Approve {
                game,
                theme,
                targets: cells,
                land: *land,
                commit: commit.as_deref(),
                verdicts: verdict,
                shown: shown.as_deref(),
                words: words.as_deref(),
            },
            *dry_run,
        ),
        PoseCmd::Unapprove {
            game,
            theme,
            cells,
            why,
            land,
            commit,
            dry_run,
        } => crate::theme_pose_unapprove::run(
            paths,
            &crate::theme_pose_unapprove::Unapprove {
                game,
                theme,
                cells,
                why,
                land: *land,
                commit: commit.as_deref(),
            },
            *dry_run,
        ),
        PoseCmd::Hint {
            game,
            theme,
            cell,
            out,
            form,
            keep,
            drop,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            let picture =
                crate::theme_pose_editor::picked_picture(&run, cell).ok_or_else(|| {
                    anyhow!(
                        "{cell} has no candidate in {}: a hint sheet is cut from a picture",
                        run.display()
                    )
                })?;
            let ground =
                gp_mcp::layers::ground_of(&run, cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
            let img = gp_theme::pix::Rgba::load(&picture)
                .map_err(|e| anyhow!("{}: {e}", picture.display()))?;
            let form = crate::theme_hint::Form::of(
                &form
                    .clone()
                    .unwrap_or_else(|| gp_mcp::layers::look_form_of(&run, cell)),
            );
            let sheet = crate::theme_hint::sheet(&img, ground, form)
                .ok_or_else(|| anyhow!("{}: no figure found on its ground", picture.display()))?;
            std::fs::write(out, sheet.png())?;
            let on = gp_mcp::layers::GROUNDS
                .iter()
                .find(|g| g.1 == ground)
                .map_or("its ground", |g| g.0);
            let mut text = format!(
                "{}: the hint sheet of {cell}'s picked picture, on {on}\n",
                out.display()
            );
            if *keep || *drop {
                let who = gp_mcp::layers::set_look(&run, cell, *keep).map_err(|e| anyhow!(e))?;
                text.push_str(&if *keep {
                    format!(
                        "kept {cell} as the look of {who}'s other poses: each sends it as @look\n"
                    )
                } else {
                    format!("{who} keeps no look now\n")
                });
            }
            Ok(Outcome::ok(
                serde_json::json!({"cell": cell, "ground": on, "out": out, "picture": picture}),
                text,
            ))
        }
        PoseCmd::Sheet {
            game,
            theme,
            cells,
            out,
            character,
            all,
            banks,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            let ctx = crate::theme_pose_editor::bank_ctx(paths, game, theme, &run);
            crate::theme_pose_sheet::run(&run, cells, character.as_deref(), *all, &ctx, *banks, out)
        }
        PoseCmd::Banks {
            game,
            theme,
            write,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            let ctx = crate::theme_pose_editor::bank_ctx(paths, game, theme, &run);
            let most =
                crate::theme_board::read_banks(&crate::theme_board::sheet_dir(&paths.home, game));
            crate::theme_pose_banks::run(&run, &ctx, &most, *write)
        }
        PoseCmd::Codes {
            game,
            theme,
            from,
            slot,
            write,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            crate::theme_pose_codes::run(&run, from, slot, *write)
        }
        PoseCmd::Part {
            game,
            theme,
            sprite,
            like,
            boxes,
            label,
            pose,
            write,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            // The theme the run cuts its pieces through, whose cut rules
            // hide the part.
            let cut = crate::theme_pose_editor::enhance_args(&run)
                .ok()
                .and_then(|a| a.theme)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "{}: {}",
                        run.display(),
                        crate::theme_generate::NO_THEME_FOR_A_PART
                    )
                })?;
            crate::theme_pose_part::run(
                &run,
                &cut,
                &crate::theme_pose_part::Ask {
                    sprite,
                    like,
                    boxes,
                    label: label.as_deref(),
                    pose: pose.as_deref(),
                },
                *write,
            )
        }
        PoseCmd::Move {
            game,
            theme,
            write,
            take_newer,
            src,
        } => move_run(paths, game, theme, src.as_ref(), *write, *take_newer),
        PoseCmd::Calls { game, theme, run } => {
            let run = run
                .clone()
                .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
            let c = crate::theme_pose_calls::check(&run);
            let mut o = Outcome::ok(json!(c), c.text());
            if !c.holds() {
                o.exit = 1;
            }
            Ok(o)
        }
        PoseCmd::Backfill {
            game,
            theme,
            write,
            run,
        } => {
            let run = run
                .clone()
                .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
            let b = crate::theme_pose_calls::backfill(&run, *write)?;
            let after = crate::theme_pose_calls::check(&run);
            let mut text = b.text();
            if *write {
                text.push_str(&after.text());
            }
            Ok(Outcome::ok(json!({"backfill": b, "check": after}), text))
        }
        PoseCmd::Show {
            game,
            theme,
            cell,
            run,
        } => {
            let seed = if run.is_none() {
                seeded(paths, game, theme, None)
            } else {
                None
            };
            let run = run_of(paths, game, theme, run.as_ref())?;
            if pose::read(&run, cell).is_none() && pose::candidates(&run, cell).is_empty() {
                bail!(
                    "{cell}: no pose of that name has a record or a candidate in {}",
                    run.display()
                );
            }
            let mut v = pose::show(&run, cell);
            let mut text = show_text(cell, &v);
            // The decision that its approved picture stays, and whether
            // it still counts.
            if let Some(s) = pose::read(&run, cell).and_then(|r| pose::standing(&run, &r)) {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                v["kept_stands"] = json!(s.stands());
                v["kept_fallen"] = json!(s.fallen);
                text.push_str(&if s.stands() {
                    format!("kept as approved by decision, {}\n", s.decision.words())
                } else {
                    format!(
                        "a decision to keep its approved picture, by {} on {}, no longer counts: {}\n",
                        s.decision.by,
                        s.decision.at,
                        s.fallen.join("; ")
                    )
                });
            }
            Ok(with_seed(Outcome::ok(v, text), seed))
        }
        PoseCmd::RecipeCheck {
            game,
            theme,
            run,
            src,
        } => {
            // The copy named, else the theme's source's pose run, else
            // the home's (GitHub issue 129).
            let src = src_of(game, theme, src.as_ref());
            let (run, place) = match (run, &src) {
                (None, Some(src)) => {
                    match crate::theme_catalogue::run_of(paths, game, theme, None, src) {
                        (Some(run), _, place) => (run, place),
                        (None, why, _) => bail!("{why}: no run of that theme"),
                    }
                }
                (None, None) => (
                    run_of(paths, game, theme, None)?,
                    crate::theme_catalogue::PLACE_HOME,
                ),
                (Some(_), _) => (
                    run_of(paths, game, theme, run.as_ref())?,
                    crate::theme_catalogue::PLACE_NAMED,
                ),
            };
            let all = pose::recipe_check(&run);
            let mut text = check_text(&all);
            if place == crate::theme_catalogue::PLACE_HOME {
                text.push_str(&match &src {
                    Some(src) => format!(
                        "{}\n",
                        crate::theme_catalogue::home_words(&run, &pose::source_run(src))
                    ),
                    None => format!(
                        "the poses were read in the home's run folder, {}: no games checkout was found (run it there, set GP_GAMES_DIR, or give --src), so the theme's source was not looked for\n",
                        run.display()
                    ),
                });
            }
            // The source is read though the home has approved more.
            if place == crate::theme_catalogue::PLACE_SOURCE
                && let Some(words) =
                    pose::source_behind_words(&run, &pose::run_dir(&paths.home, game, theme))
            {
                text.push_str(&words);
                text.push('\n');
            }
            let whole = all.iter().all(pose::Checked::complete);
            // A pose kept as approved by a decision that stands is done.
            let settled = all.iter().all(pose::Checked::settled);
            let mut o = Outcome::ok(
                json!({"run": run, "place": place, "poses": all, "complete": whole, "settled": settled}),
                text,
            );
            o.exit = u8::from(!settled);
            Ok(o)
        }
        PoseCmd::Keep {
            game,
            theme,
            cells,
            why,
            by,
            date,
            remove,
            write,
            src,
        } => {
            let seed = seeded(paths, game, theme, src.as_ref());
            let at_place = place_of(paths, game, theme, src.as_ref(), *write)?;
            let run = at_place.run.clone();
            if *write {
                refuse_dirty(&at_place, cells)?;
            }
            let before = bytes_of(&run, cells);
            // A decision the home's record keeps and the source's does
            // not (taken out of the checkout before it landed, or removed
            // by a landing from another machine) is taken back in the
            // home: left there, the pose editor would show a decision the
            // truth does not have.
            let home_alone: Vec<String> = match (&at_place.home, *remove) {
                (Some(home), true) => cells
                    .iter()
                    .filter(|c| {
                        pose::read(&run, c).is_some_and(|r| {
                            r.kept.is_none()
                                && pose::read(home, c)
                                    .is_some_and(|h| h.kept.is_some() && h.picked == r.picked)
                        })
                    })
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            };
            let in_run: Vec<String> = cells
                .iter()
                .filter(|c| !home_alone.contains(c))
                .cloned()
                .collect();
            let done = if *remove {
                let go =
                    |w: bool| -> std::result::Result<Vec<pose::Keeping>, Vec<(String, String)>> {
                        let mut out = Vec::new();
                        if !in_run.is_empty() {
                            out.extend(pose::unkeep(&run, &in_run, w)?);
                        }
                        if let Some(home) =
                            at_place.home.as_ref().filter(|_| !home_alone.is_empty())
                        {
                            out.extend(pose::unkeep(home, &home_alone, w)?);
                        }
                        Ok(out)
                    };
                // Every pose is checked in both places before one is written.
                match go(false) {
                    Ok(_) if *write => go(true),
                    other => other,
                }
            } else {
                let Some(why) = why else {
                    bail!("say why the approved picture stays: --why WORDS");
                };
                let at = date.as_ref().map_or_else(today, |d| d.trim().to_owned());
                pose::keep(
                    &run,
                    cells,
                    by.as_deref().unwrap_or(KEEP_BY),
                    &at,
                    why,
                    *write,
                )
            };
            match done {
                Ok(all) => {
                    let mut text = keep_text(&all, *remove, *write);
                    let mut l = Landed::default();
                    if !home_alone.is_empty() {
                        text.push_str(&format!(
                            "{} in the home's run folder alone, since the theme's source keeps no decision for {}: {}\n",
                            if *write { "taken back" } else { "would be taken back" },
                            if home_alone.len() == 1 { "it" } else { "them" },
                            home_alone.join(", ")
                        ));
                    }
                    if *write {
                        let cells: Vec<String> = all
                            .iter()
                            .map(|k| k.cell.clone())
                            .filter(|c| !home_alone.contains(c))
                            .collect();
                        l = landed(
                            &at_place,
                            game,
                            theme,
                            &cells,
                            if *remove { "keep-removed" } else { "keep" },
                            &before,
                            &|from, to| to.kept.clone_from(&from.kept),
                        )?;
                        text.push_str(&l.text);
                    }
                    Ok(with_seed(
                        Outcome::ok(
                            json!({
                                "run": run,
                                "place": at_place.place,
                                "home": at_place.home,
                                "same_in_home": l.same_in_home,
                                "home_alone": home_alone,
                                "files": l.files,
                                "left": l.left,
                                "commit": l.commit,
                                "next": l.next,
                                "poses": all,
                                "refused": [],
                                "remove": remove,
                                "written": write,
                            }),
                            text,
                        ),
                        seed,
                    ))
                }
                Err(refused) => {
                    // A refusal of the arguments names no pose.
                    if let [(cell, why)] = &refused[..]
                        && cell.is_empty()
                    {
                        bail!("{why}");
                    }
                    let bad: std::collections::BTreeSet<&str> =
                        refused.iter().map(|(c, _)| c.as_str()).collect();
                    let mut t = format!(
                        "{} of {} {} refused; nothing was written:\n",
                        bad.len(),
                        cells.len(),
                        if cells.len() == 1 { "pose" } else { "poses" }
                    );
                    for (cell, why) in &refused {
                        t.push_str(&format!("  {cell}: {why}\n"));
                    }
                    let mut o = Outcome::ok(
                        json!({
                            "run": run,
                            "place": at_place.place,
                            "poses": [],
                            "refused": refused
                                .iter()
                                .map(|(cell, why)| json!({"cell": cell, "why": why}))
                                .collect::<Vec<_>>(),
                            "remove": remove,
                            "written": false,
                        }),
                        t,
                    );
                    o.exit = 1;
                    Ok(o)
                }
            }
        }
        PoseCmd::Guide(a) => crate::theme_pose_guide::run(a, paths),
        PoseCmd::Refs {
            game,
            theme,
            cells,
            write,
            run,
            sheet,
            rules,
            rom,
        } => {
            let seed = if run.is_none() {
                seeded(paths, game, theme, None)
            } else {
                None
            };
            let o = crate::theme_pose_refs::run(
                &crate::theme_pose_refs::RefsArgs {
                    game,
                    theme,
                    cells,
                    write: *write,
                    run: run.as_deref(),
                    sheet: sheet.as_deref(),
                    rules: rules.as_deref(),
                    rom: rom.as_deref(),
                },
                paths,
            )?;
            Ok(with_seed(o, seed))
        }
        PoseCmd::RecipeFill {
            game,
            theme,
            write,
            src,
        } => {
            let seed = seeded(paths, game, theme, src.as_ref());
            let at_place = place_of(paths, game, theme, src.as_ref(), *write)?;
            let run = at_place.run.clone();
            let every: Vec<String> = crate::theme_pose_editor::records(&run)
                .into_iter()
                .map(|r| r.cell)
                .collect();
            let before = bytes_of(&run, &every);
            // What the source does not record, the home may still.
            let also: Vec<&std::path::Path> = at_place.home.iter().map(PathBuf::as_path).collect();
            if *write {
                // The records it would fill, held to the checkout first.
                let would: Vec<String> = pose::recipe_fill_from(&run, &also, false)
                    .map_err(|e| anyhow!("{e}"))?
                    .into_iter()
                    .filter(|f| !f.filled.is_empty())
                    .map(|f| f.cell)
                    .collect();
                refuse_dirty(&at_place, &would)?;
            }
            let all = pose::recipe_fill_from(&run, &also, *write).map_err(|e| anyhow!("{e}"))?;
            let mut text = fill_text(&all, *write);
            let mut l = Landed::default();
            let cells: Vec<String> = all
                .iter()
                .filter(|f| !f.filled.is_empty())
                .map(|f| f.cell.clone())
                .collect();
            if *write && !cells.is_empty() {
                l = landed(
                    &at_place,
                    game,
                    theme,
                    &cells,
                    "recipe-fill",
                    &before,
                    // The source's recipe, which took what the home's knew
                    // first; a field the home knows is never made unknown.
                    &|from, to| {
                        let mut a = from.approved_recipe.clone();
                        if let (Some(a), Some(old)) = (a.as_mut(), to.approved_recipe.as_ref()) {
                            a.take_known(old);
                        }
                        to.approved_recipe = a;
                    },
                )?;
                text.push_str(&l.text);
            }
            Ok(with_seed(
                Outcome::ok(
                    json!({
                        "run": run,
                        "place": at_place.place,
                        "home": at_place.home,
                        "same_in_home": l.same_in_home,
                        "files": l.files,
                        "left": l.left,
                        "commit": l.commit,
                        "next": l.next,
                        "poses": all,
                        "written": write,
                    }),
                    text,
                ),
                seed,
            ))
        }
        PoseCmd::Prune {
            game,
            theme,
            write,
            keep,
        } => {
            let seed = seeded(paths, game, theme, None);
            let run = pose::run_dir(&paths.home, game, theme);
            if !std::fs::exists(&run).unwrap_or(false) {
                bail!("{} is not there: no run of that theme", run.display());
            }
            let p = pose::prune(&run, *keep, *write).map_err(|e| anyhow!("{e}"))?;
            let mut text = prune_text(&p);
            let mut v = serde_json::to_value(&p)?;
            v["run"] = json!(run);
            v["keep"] = json!(keep);
            // A prune marks lines of approved poses' candidates, in the
            // home alone.
            if p.written && !p.goes.is_empty() {
                let words = prune_home_only_words(game, theme);
                text.push_str(&words);
                text.push('\n');
                v["home_only"] = json!(words);
            }
            Ok(with_seed(Outcome::ok(v, text), seed))
        }
        PoseCmd::FigureBox {
            game,
            theme,
            cell,
            r#box,
            clear,
        } => {
            let seed = seeded(paths, game, theme, None);
            let run = pose::run_dir(&paths.home, game, theme);
            if !std::fs::exists(&run).unwrap_or(false) {
                bail!("{} is not there: no run of that theme", run.display());
            }
            let said = |b: Option<[u32; 4]>| match b {
                Some([x, y, w, h]) => format!(
                    "{cell}: its figure is the box {x},{y} {w} by {h} of its original; its next call and its next APPROVE place the figure by it\n"
                ),
                None => {
                    format!("{cell}: no figure box; its figure is placed by the whole original\n")
                }
            };
            let now = if *clear {
                pose::set_figure_box(&run, cell, None)
                    .map_err(|e| anyhow!("{e}"))?
                    .figure_box
            } else if let [x, y, w, h] = r#box[..] {
                pose::set_figure_box(&run, cell, Some([x, y, w, h]))
                    .map_err(|e| anyhow!("{e}"))?
                    .figure_box
            } else {
                pose::read(&run, cell).and_then(|r| r.figure_box)
            };
            Ok(with_seed(
                Outcome::ok(
                    json!({
                        "run": run,
                        "cell": cell,
                        "figure_box": now,
                        "original": pose::original_size(&run, cell),
                        "written": *clear || !r#box.is_empty(),
                    }),
                    said(now),
                ),
                seed,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    /// GitHub issue 276: a record with the person's uncommitted edits,
    /// modified or staged, is refused before a write, named; a clean one,
    /// and a write in the home, pass.
    #[test]
    fn a_record_with_uncommitted_edits_is_refused_before_a_write() {
        use super::*;
        let d = tempfile::tempdir().unwrap();
        let top = d.path().canonicalize().unwrap();
        let run = top.join("agame/themes/alook-src/pose-run");
        let rec = |c: &str| pose::record_path(&run, c);
        std::fs::create_dir_all(rec("R01").parent().unwrap()).unwrap();
        let git = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .current_dir(&top)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        git(&["init", "-q"]);
        for c in ["R01", "R02", "R03"] {
            std::fs::write(rec(c), "a").unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "records"]);
        let p = Place {
            run: run.clone(),
            home: None,
            place: crate::theme_catalogue::PLACE_SOURCE,
            home_only: String::new(),
        };
        let all = ["R01".to_owned(), "R02".to_owned(), "R03".to_owned()];
        assert!(refuse_dirty(&p, &all).is_ok());
        std::fs::write(rec("R01"), "mine").unwrap();
        std::fs::write(rec("R02"), "staged").unwrap();
        git(&["add", "--", rec("R02").to_str().unwrap()]);
        let e = refuse_dirty(&p, &all).unwrap_err().to_string();
        assert!(e.contains("R01.toml") && e.contains("R02.toml"), "{e}");
        assert!(!e.contains("R03"), "{e}");
        assert!(e.starts_with("nothing was written"), "{e}");
        assert!(refuse_dirty(&p, &["R03".to_owned()]).is_ok());
        let home = Place {
            place: crate::theme_catalogue::PLACE_HOME,
            ..p
        };
        assert!(refuse_dirty(&home, &all).is_ok());
    }

    use super::*;

    /// GitHub issue 101: `gp theme pose keep` lists what it would write
    /// without --write, writes the decision with it, refuses every pose
    /// when one is not approved (exit 1, nothing written), and takes the
    /// decision back with --remove; recipe-check then counts the pose
    /// done and says the decision.
    #[test]
    fn keep_writes_a_poses_decision_all_or_nothing_and_recipe_check_says_it() {
        let d = tempfile::tempdir().unwrap();
        let (_, _, run0) = crate::theme_catalogue::tests::made_up(d.path());
        let paths = crate::theme_catalogue::tests::paths(d.path());
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        std::fs::create_dir_all(run.parent().unwrap()).unwrap();
        std::fs::rename(run0, &run).unwrap();
        // A third pose, not approved.
        pose::write(
            &run,
            &pose::Record {
                cell: "R03".into(),
                picked: "c".repeat(64),
                ..pose::Record::default()
            },
        )
        .unwrap();
        let keep = |cells: &[&str], remove: bool, write: bool| {
            super::run(
                &PoseCmd::Keep {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    cells: cells.iter().map(|c| (*c).to_owned()).collect(),
                    why: (!remove).then(|| "The approved one reads better.".to_owned()),
                    by: None,
                    date: (!remove).then(|| "2026-12-02".to_owned()),
                    remove,
                    write,
                    src: Some(paths.home.join("no-source")),
                },
                &paths,
            )
            .unwrap()
        };
        let check = || {
            super::run(
                &PoseCmd::RecipeCheck {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    run: None,
                    src: Some(paths.home.join("no-source")),
                },
                &paths,
            )
            .unwrap()
        };
        // Before: the guest's recipe has unknown fields, and the check
        // exits 1.
        let o = check();
        assert_eq!(o.exit, 1);
        assert_eq!(o.json["settled"], false);
        assert!(!o.text.contains("kept as approved"), "{}", o.text);

        // One pose not approved: both are refused, nothing is written.
        let o = keep(&["R02", "R03"], false, true);
        assert_eq!(o.exit, 1);
        assert!(
            o.text.starts_with(
                "1 of 2 poses refused; nothing was written:\n  R03: it is not approved"
            ),
            "{}",
            o.text
        );
        assert_eq!(o.json["refused"][0]["cell"], "R03");
        assert_eq!(pose::read(&run, "R02").unwrap().kept, None);

        // Without --write: a list.
        let picked = pose::read(&run, "R02").unwrap().picked;
        let look = pose::read(&run, "R01").unwrap().picked;
        let global = pose::sha_of(crate::theme_catalogue::tests::GLOBAL);
        let o = keep(&["R02"], false, false);
        assert_eq!(o.exit, 0);
        assert_eq!(
            o.text,
            format!(
                "would mark R02: its approved picture {} kept as approved, by owner on 2026-12-02: The approved one reads better.\n  decided against: its look, pose R01 @ {}; layer global {}\n1 pose's decision would be written; nothing was written: give --write\n",
                &picked[..12],
                &look[..12],
                &global[..12]
            )
        );
        assert_eq!(o.json["written"], false);
        assert_eq!(pose::read(&run, "R02").unwrap().kept, None);

        // With it: the record has the decision.
        let o = keep(&["R02"], false, true);
        assert!(o.text.starts_with("marked R02: "), "{}", o.text);
        assert!(
            o.text.contains("\n1 pose's decision written\n"),
            "{}",
            o.text
        );
        let k = pose::read(&run, "R02").unwrap().kept.unwrap();
        assert_eq!(
            (k.by.as_str(), k.at.as_str(), k.picture.as_str()),
            ("owner", "2026-12-02", picked.as_str())
        );
        assert_eq!(o.json["poses"][0]["kept"]["look"], "R01");
        assert_eq!(o.json["poses"][0]["kept"]["looks"][0]["picked"], look);
        assert_eq!(o.json["poses"][0]["kept"]["layers"][0]["sha256"], global);

        // The check: the guest is done by the decision, said on its line
        // and in the count, and the exit is 0.
        let o = check();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["complete"], false);
        assert_eq!(o.json["settled"], true);
        assert!(
            o.text.contains(
                "R02: unknown: settings, gp\nR02: kept as approved by decision, by owner on 2026-12-02: The approved one reads better.\n"
            ),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(
                "\n1 more is kept as approved by decision, and counted done: what its recipe lacks stays unknown\n"
            ),
            "{}",
            o.text
        );
        assert_eq!(
            o.json["poses"][1]["kept"],
            "by owner on 2026-12-02: The approved one reads better."
        );

        // gp theme pose show says it too.
        let show = || {
            super::run(
                &PoseCmd::Show {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    cell: "R02".into(),
                    run: None,
                },
                &paths,
            )
            .unwrap()
        };
        let o = show();
        assert!(
            o.text.ends_with(
                "kept as approved by decision, by owner on 2026-12-02: The approved one reads better.\n"
            ),
            "{}",
            o.text
        );
        assert_eq!(o.json["kept_stands"], true);
        assert_eq!(o.json["kept"]["picture"], picked);

        // The look's pose picks another picture: the decision no longer
        // counts, and the check says why.
        let mut r01 = pose::read(&run, "R01").unwrap();
        let was = std::mem::replace(&mut r01.picked, "b".repeat(64));
        pose::write(&run, &r01).unwrap();
        let o = check();
        assert_eq!(o.exit, 1);
        assert!(
            o.text.contains(
                "R02: a decision to keep its approved picture, by owner on 2026-12-02, no longer counts: its look, pose R01, has another picked picture than when the decision was made"
            ),
            "{}",
            o.text
        );
        let o = show();
        assert_eq!(o.json["kept_stands"], false);
        assert!(
            o.text
                .contains("a decision to keep its approved picture, by owner on 2026-12-02, no longer counts: "),
            "{}",
            o.text
        );
        r01.picked = was;
        pose::write(&run, &r01).unwrap();

        // Taken back.
        let o = keep(&["R02"], true, false);
        assert!(
            o.text.starts_with("would take back R02's decision"),
            "{}",
            o.text
        );
        assert!(pose::read(&run, "R02").unwrap().kept.is_some());
        let o = keep(&["R02"], true, true);
        assert!(
            o.text.contains("\n1 pose's decision taken back\n"),
            "{}",
            o.text
        );
        assert_eq!(pose::read(&run, "R02").unwrap().kept, None);
        assert_eq!(check().exit, 1);
        // Nothing to take back: refused.
        let o = keep(&["R02"], true, true);
        assert_eq!(o.exit, 1);
        assert!(
            o.text
                .contains("R02: its record keeps no decision to take back")
        );
    }

    #[test]
    fn the_command_sets_shows_and_clears_a_poses_figure_box() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        std::fs::create_dir_all(run.join("poses")).unwrap();
        let cmd = |b: &[u32], clear: bool| PoseCmd::FigureBox {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            cell: "R01".into(),
            r#box: b.to_vec(),
            clear,
        };
        let o = super::run(&cmd(&[0, 64, 64, 64], false), &paths).unwrap();
        assert_eq!(o.json["figure_box"], json!([0, 64, 64, 64]));
        assert_eq!(o.json["written"], true);
        assert_eq!(
            pose::read(&run, "R01").unwrap().figure_box,
            Some([0, 64, 64, 64])
        );
        // With neither, it reads.
        let o = super::run(&cmd(&[], false), &paths).unwrap();
        assert_eq!(o.json["figure_box"], json!([0, 64, 64, 64]));
        assert_eq!(o.json["written"], false);
        let o = super::run(&cmd(&[], true), &paths).unwrap();
        assert!(o.json["figure_box"].is_null());
        assert_eq!(pose::read(&run, "R01").unwrap().figure_box, None);
        // No run of that theme: nothing is made.
        let other = PoseCmd::FigureBox {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            cell: "R01".into(),
            r#box: vec![0, 0, 8, 8],
            clear: false,
        };
        assert!(super::run(&other, &paths).is_err());
    }

    /// GitHub issue 113: without --write the command lists what would go
    /// and its bytes and writes nothing; with it the older candidate's
    /// picture goes and its line stays.
    #[test]
    fn the_command_lists_a_runs_old_candidates_and_takes_them_only_with_write() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        let made = |words: &'static str| pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: words,
            refs: vec!["orig".into()],
        };
        let mut shas = Vec::new();
        for (n, bytes) in ["the first try", "the second try"].iter().enumerate() {
            let f = d.path().join(format!("{n}.png"));
            std::fs::write(&f, bytes).unwrap();
            shas.push(
                pose::add_candidate(&run, "R01", &f, &made("Draw him."))
                    .unwrap()
                    .sha256,
            );
        }
        pose::approve(&run, "R01", Some(&shas[1])).unwrap();
        let cmd = |write: bool, keep: usize| PoseCmd::Prune {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            write,
            keep,
        };
        let old = pose::picture(&run, "R01", &shas[0]);
        let o = super::run(&cmd(false, 0), &paths).unwrap();
        assert_eq!(o.json["goes"][0]["sha256"], shas[0]);
        assert_eq!(o.json["bytes"], "the first try".len());
        assert_eq!(o.json["written"], false);
        assert!(o.text.contains("R01 round 1") && o.text.contains("13 bytes"));
        assert!(o.text.contains("nothing was written"), "{}", o.text);
        assert!(old.is_file());
        // The newest older one kept on request: nothing goes.
        let o = super::run(&cmd(true, 1), &paths).unwrap();
        assert_eq!(o.json["goes"], json!([]));
        assert!(old.is_file());
        let o = super::run(&cmd(true, 0), &paths).unwrap();
        assert_eq!(o.json["written"], true);
        assert!(o.text.contains("1 picture of older candidates removed"));
        // The lines it marked are approved poses', in the home alone.
        assert!(
            o.text.ends_with(&format!(
                "{}\n",
                pose::home_only_words("mosshop", "hilltop")
            )),
            "{}",
            o.text
        );
        assert!(o.json["home_only"].is_string());
        assert!(!old.is_file());
        assert!(pose::picture(&run, "R01", &shas[1]).is_file());
        let c = pose::candidates(&run, "R01");
        assert!(c[0].pruned && !c[1].pruned && c[0].prompt == "Draw him.");
        let o = super::run(&cmd(true, 0), &paths).unwrap();
        assert!(o.text.contains("nothing to prune"), "{}", o.text);
        // No run of that theme: an error, and no folder made.
        let other = PoseCmd::Prune {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            write: true,
            keep: 0,
        };
        assert!(super::run(&other, &paths).is_err());
    }

    /// GitHub issue 114: `show` prints an approved pose's recipe,
    /// `recipe-check` lists each approved pose with what its recipe lacks
    /// and exits 1 until all are complete, and `recipe-fill` lists without
    /// --write and fills with it.
    #[test]
    fn the_commands_show_check_and_fill_an_approved_poses_recipe() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.91),
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let f = d.path().join("a.png");
        std::fs::write(&f, "the first try").unwrap();
        let orig = d.path().join("orig.png");
        std::fs::write(&orig, "the frame").unwrap();
        let sent = pose::Sent {
            settings: [("ratio".to_owned(), "auto_1k".to_owned())]
                .into_iter()
                .collect(),
            references: vec![pose::sent_ref(
                &run,
                "R01",
                "orig",
                &orig,
                &pose::sha_of("the frame"),
                None,
            )],
            call: "enhance:R01@aa11".into(),
            task: "task-1".into(),
            ..pose::Sent::default()
        };
        pose::add_candidate_sent(&run, "R01", &f, &made, Some(&sent)).unwrap();
        // R02 was approved before the recipe was kept.
        let g = d.path().join("b.png");
        std::fs::write(&g, "another try").unwrap();
        let old = pose::add_candidate(&run, "R02", &g, &made).unwrap();
        pose::approve(&run, "R02", None).unwrap();
        let mut r = pose::read(&run, "R02").unwrap();
        r.approved_recipe = None;
        pose::write(&run, &r).unwrap();
        std::fs::write(
            run.join("ledger.jsonl"),
            format!(
                "{}\n",
                json!({"event": "downloaded", "call": "enhance:R02", "key": "enhance:R02@bb22", "attempt": 0, "note": old.sha256})
            ),
        )
        .unwrap();
        let show = |cell: &str| PoseCmd::Show {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            cell: cell.into(),
            run: None,
        };
        // An open pose: no recipe, the prompt its next call sends.
        let o = super::run(&show("R01"), &paths).unwrap();
        assert!(
            o.text.contains("R01: not approved, 1 candidate"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("RECIPE"), "{}", o.text);
        pose::approve(&run, "R01", None).unwrap();
        let o = super::run(&show("R01"), &paths).unwrap();
        assert!(
            o.text.contains("THE RECIPE OF ITS APPROVED PICTURE"),
            "{}",
            o.text
        );
        assert!(o.text.contains("model: seedream5.5"), "{}", o.text);
        assert!(o.text.contains("ratio auto_1k"), "{}", o.text);
        assert!(o.text.contains("@orig: "), "{}", o.text);
        assert!(o.text.contains("enhance:R01@aa11"), "{}", o.text);
        assert_eq!(o.json["approved_recipe"]["task"], "task-1");
        let o = super::run(&show("R02"), &paths).unwrap();
        assert!(o.text.contains("keeps no recipe"), "{}", o.text);
        assert!(super::run(&show("R09"), &paths).is_err());

        let check = PoseCmd::RecipeCheck {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            run: None,
            src: Some(paths.home.join("no-source")),
        };
        let o = super::run(&check, &paths).unwrap();
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("R02: unknown: every field"), "{}", o.text);
        assert!(
            o.text
                .contains("0 of 2 approved poses have a complete recipe"),
            "{}",
            o.text
        );
        let fill = |write: bool| PoseCmd::RecipeFill {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            write,
            src: Some(paths.home.join("no-source")),
        };
        let was = std::fs::read(pose::record_path(&run, "R02")).unwrap();
        let o = super::run(&fill(false), &paths).unwrap();
        assert!(o.text.contains("R02: filled recipe"), "{}", o.text);
        assert!(o.text.contains("nothing was written"), "{}", o.text);
        assert_eq!(std::fs::read(pose::record_path(&run, "R02")).unwrap(), was);
        let o = super::run(&fill(true), &paths).unwrap();
        assert!(o.text.contains("recipes written"), "{}", o.text);
        let a = pose::read(&run, "R02").unwrap().approved_recipe.unwrap();
        assert_eq!(a.call, "enhance:R02@bb22");
        assert_eq!(a.model, "seedream5.5");
        assert!(a.unknown().contains(&"references"));
        let o = super::run(&check, &paths).unwrap();
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("R02: unknown: "), "{}", o.text);
        assert!(o.text.contains("references"), "{}", o.text);
        // The approved picture gone: named as no longer there.
        std::fs::remove_file(pose::picture(&run, "R02", &old.sha256)).unwrap();
        let o = super::run(&check, &paths).unwrap();
        assert!(o.text.contains("R02: no longer there: "), "{}", o.text);
        // No run of that theme: an error.
        let other = PoseCmd::RecipeCheck {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            run: None,
            src: Some(paths.home.join("no-source")),
        };
        assert!(super::run(&other, &paths).is_err());
    }

    const G: &str = "agame";
    const T: &str = "alook";

    /// The catalogue's made-up theme in a made-up games checkout and
    /// home: (the home's paths, the games checkout, the theme's source
    /// folder, the run folder in the home).
    fn laid_out(d: &std::path::Path) -> (Paths, PathBuf, PathBuf, PathBuf) {
        let (theme0, src0, run0) = crate::theme_catalogue::tests::made_up(d);
        let paths = crate::theme_catalogue::tests::paths(d);
        let games = d.join("games");
        let themes = games.join(G).join("themes");
        let src = themes.join(format!("{T}-src"));
        let run = pose::run_dir(&paths.home, G, T);
        std::fs::create_dir_all(themes.join(T)).unwrap();
        std::fs::create_dir_all(run.parent().unwrap()).unwrap();
        std::fs::rename(theme0, themes.join(T).join("theme")).unwrap();
        std::fs::rename(src0, &src).unwrap();
        std::fs::rename(run0, &run).unwrap();
        (paths, games, src, run)
    }

    fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let (f, t) = (e.path(), to.join(e.file_name()));
            if f.is_dir() {
                copy_dir(&f, &t);
            } else {
                std::fs::copy(&f, &t).unwrap();
            }
        }
    }

    fn git(dir: &std::path::Path, args: &[&str]) {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// Makes `games` a git checkout with its own author, its files
    /// committed as the tip, as gp's own commits need one.
    fn repo(games: &std::path::Path) {
        git(games, &["init", "-q"]);
        git(games, &["config", "user.email", "t@t"]);
        git(games, &["config", "user.name", "t"]);
        git(games, &["config", "commit.gpgsign", "false"]);
        git(games, &["add", "-A"]);
        git(games, &["commit", "-q", "-m", "tip"]);
    }

    /// The commits of `games`, newest first, and whether its files are as
    /// HEAD has them.
    fn log(games: &std::path::Path) -> (Vec<String>, bool) {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(games)
            .args(["log", "--format=%s"])
            .output()
            .unwrap();
        let st = std::process::Command::new("git")
            .arg("-C")
            .arg(games)
            .args(["status", "--porcelain"])
            .output()
            .unwrap();
        (
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::to_owned)
                .collect(),
            st.stdout.is_empty(),
        )
    }

    /// No patch file is written below the home.
    fn no_patch(paths: &Paths) {
        let mut stack = vec![paths.home.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                assert!(
                    p.extension().is_none_or(|x| x != "patch"),
                    "{} is a patch",
                    p.display()
                );
                if p.is_dir() {
                    stack.push(p);
                }
            }
        }
    }

    fn check_in(paths: &Paths, src: &std::path::Path) -> Outcome {
        super::run(
            &PoseCmd::RecipeCheck {
                game: G.into(),
                theme: T.into(),
                run: None,
                src: Some(src.to_owned()),
            },
            paths,
        )
        .unwrap()
    }

    fn keep_in(
        paths: &Paths,
        src: &std::path::Path,
        cells: &[&str],
        remove: bool,
        write: bool,
    ) -> Outcome {
        super::run(
            &PoseCmd::Keep {
                game: G.into(),
                theme: T.into(),
                cells: cells.iter().map(|c| (*c).to_owned()).collect(),
                why: (!remove).then(|| "The approved one reads better.".to_owned()),
                by: None,
                date: (!remove).then(|| "2026-12-02".to_owned()),
                remove,
                write,
                src: Some(src.to_owned()),
            },
            paths,
        )
        .unwrap()
    }

    /// GitHub issue 129: the readers that count poses (recipe-check, the
    /// catalogue, the ladder's Recipes stage) take the record the theme's
    /// source keeps over a differing record in the home, and read the
    /// home, saying so, only for a theme with no pose run in its source.
    #[test]
    fn the_sources_record_is_read_over_the_homes_and_the_home_only_with_no_pose_run() {
        let d = tempfile::tempdir().unwrap();
        let (paths, games, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);
        let theme_dir = games.join(G).join("themes").join(T).join("theme");
        let cat = || crate::theme_catalogue::read(&paths, G, T, &theme_dir, &src, None).unwrap();
        let ladder = || {
            serde_json::to_value(crate::theme_ladder::derive(&paths, &games, G, T, None).unwrap())
                .unwrap()
        };
        let recipes = |l: &serde_json::Value| {
            l["stages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["key"] == "recipes")
                .unwrap()["done"]
                .as_u64()
                .unwrap()
        };

        // No pose run in the source: the home is read, and each says so.
        let o = check_in(&paths, &src);
        assert_eq!(o.exit, 1);
        assert_eq!(o.json["place"], "home");
        assert_eq!(o.json["run"], json!(home));
        assert!(
            o.text.ends_with(&format!(
                "the poses were read in the home's run folder, {}: the theme's source keeps no pose run ({} is not there), so no pose of the theme has landed and none of this is in the games repo\n",
                home.display(),
                src_run.display()
            )),
            "{}",
            o.text
        );
        let v = cat();
        assert_eq!(v["run_place"], "home");
        assert_eq!(v["run"], json!(home));
        let l = ladder();
        let before = recipes(&l);
        assert!(
            l["read"][1]
                .as_str()
                .unwrap()
                .ends_with(", the home's run folder: the theme's source keeps no pose run, so none of them is in the games repo"),
            "{l}"
        );

        // The source keeps the run, and R02's decision is in its record
        // alone: the home's record of R02 has none.
        copy_dir(&home, &src_run);
        pose::keep(
            &src_run,
            &["R02".to_owned()],
            "owner",
            "2026-12-02",
            "The approved one reads better.",
            true,
        )
        .unwrap();
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        let o = check_in(&paths, &src);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["place"], "source");
        assert_eq!(o.json["run"], json!(src_run));
        assert!(
            o.text
                .contains("R02: kept as approved by decision, by owner on 2026-12-02"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("home's run folder"), "{}", o.text);
        let v = cat();
        assert_eq!(v["run_place"], "source");
        assert_eq!(v["run"], json!(src_run));
        let l = ladder();
        assert_eq!(recipes(&l), before + 1, "{l}");
        assert_eq!(
            l["read"][1],
            json!(format!("the poses of {}", src_run.display()))
        );
        // The other way round: a decision in the home alone is not read.
        pose::unkeep(&src_run, &["R02".to_owned()], true).unwrap();
        pose::keep(
            &home,
            &["R02".to_owned()],
            "owner",
            "2026-12-02",
            "The approved one reads better.",
            true,
        )
        .unwrap();
        assert_eq!(check_in(&paths, &src).exit, 1);
        assert_eq!(recipes(&ladder()), before);
        // --run names another place still.
        let o = super::run(
            &PoseCmd::RecipeCheck {
                game: G.into(),
                theme: T.into(),
                run: Some(home.clone()),
                src: Some(src.clone()),
            },
            &paths,
        )
        .unwrap();
        assert_eq!((o.exit, &o.json["place"]), (0, &json!("named")));
    }

    /// GitHub issue 129: `keep --write` and `keep --remove --write` write
    /// the record in the theme's source and the home's alike, and commit
    /// the source's record in the games checkout, with no patch (GitHub
    /// issue 276). A home record of another picture is
    /// left as it is and named. With no pose run in the source the home
    /// alone is written, and the output says so.
    #[test]
    fn keep_and_remove_write_the_source_and_the_home_alike_and_say_how_it_lands() {
        let d = tempfile::tempdir().unwrap();
        let (paths, games, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);

        // No pose run in the source: the home alone.
        let o = keep_in(&paths, &src, &["R02"], false, true);
        assert_eq!(o.json["place"], "home");
        assert!(
            o.text.contains("1 pose's decision written\nwritten in the home's run folder alone, ")
                && o.text.ends_with(
                    "so no pose of the theme has landed. Nothing of it is in the games repo until an approval lands the pose\n"
                ),
            "{}",
            o.text
        );
        assert!(pose::read(&home, "R02").unwrap().kept.is_some());
        assert!(!src_run.exists());
        keep_in(&paths, &src, &["R02"], true, true);

        // The source keeps the run, in a git checkout.
        copy_dir(&home, &src_run);
        repo(&games);

        // Without --write nothing is written in either place.
        let o = keep_in(&paths, &src, &["R02"], false, false);
        assert_eq!(o.json["written"], false);
        assert_eq!(pose::read(&src_run, "R02").unwrap().kept, None);
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        assert_eq!(log(&games).0.len(), 1);

        let o = keep_in(&paths, &src, &["R02"], false, true);
        assert_eq!(o.json["place"], "source");
        assert_eq!(o.json["run"], json!(src_run));
        assert_eq!(o.json["same_in_home"], json!(["R02"]));
        let k = pose::read(&src_run, "R02").unwrap().kept;
        assert_eq!(k.as_ref().map(|k| k.at.as_str()), Some("2026-12-02"));
        assert_eq!(pose::read(&home, "R02").unwrap().kept, k);
        assert_eq!(
            std::fs::read(pose::record_path(&src_run, "R02")).unwrap(),
            std::fs::read(pose::record_path(&home, "R02")).unwrap()
        );
        // GitHub issue 276: a commit in the games checkout, and no patch.
        let (commits, clean) = log(&games);
        assert_eq!(
            commits,
            ["agame: alook's pose records, keep of R02", "tip"],
            "{}",
            o.text
        );
        assert!(clean, "{}", o.text);
        no_patch(&paths);
        assert!(o.json.get("patch").is_none());
        assert_eq!(o.json["next"], json!([]));
        let sha = o.json["commit"].as_str().unwrap();
        assert!(
            o.text.contains(&format!(
                "1 pose's decision written\nwritten in the theme's source, {}\nand the same in the home's run folder, {}: R02\ncommitted {sha} in {}: agame/themes/alook-src/pose-run/poses/R02.toml. Nothing was pushed.\n",
                src_run.join("poses").display(),
                home.display(),
                games.canonicalize().unwrap().display(),
            )),
            "{}",
            o.text
        );

        // --remove: out of both, and the source is as the tip has it.
        let o = keep_in(&paths, &src, &["R02"], true, true);
        assert_eq!(o.json["same_in_home"], json!(["R02"]));
        assert_eq!(pose::read(&src_run, "R02").unwrap().kept, None);
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        assert_eq!(
            log(&games).0[0],
            "agame: alook's pose records, keep-removed of R02"
        );
        assert!(log(&games).1);
        no_patch(&paths);

        // The home has the pose with another picture: work the source
        // does not have. The source is written and the home is left.
        let mut r = pose::read(&home, "R02").unwrap();
        r.picked = "d".repeat(64);
        pose::write(&home, &r).unwrap();
        let o = keep_in(&paths, &src, &["R02"], false, true);
        assert_eq!(o.json["same_in_home"], json!([]));
        assert!(pose::read(&src_run, "R02").unwrap().kept.is_some());
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        assert!(
            o.text.contains("left as it is in the home: R02 (the home's record is of another picture or is not approved: work the source does not have)\n"),
            "{}",
            o.text
        );
    }

    /// GitHub issue 129: `recipe-fill --write` fills the source's record,
    /// from what the home still records where the source records nothing
    /// (here the ledger's call), and writes the home's record alike.
    #[test]
    fn recipe_fill_fills_the_sources_record_from_the_homes_ledger_and_the_home_alike() {
        let d = tempfile::tempdir().unwrap();
        let (paths, _, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);
        copy_dir(&home, &src_run);
        let picked = pose::read(&home, "R02").unwrap().picked;
        for run in [&home, &src_run] {
            let mut r = pose::read(run, "R02").unwrap();
            r.approved_recipe.as_mut().unwrap().call = pose::UNKNOWN.into();
            pose::write(run, &r).unwrap();
        }
        std::fs::write(
            home.join("ledger.jsonl"),
            format!(
                "{}\n",
                json!({"event": "downloaded", "key": "enhance:R02@bb22", "attempt": 0, "note": picked})
            ),
        )
        .unwrap();
        let fill = |write: bool| {
            super::run(
                &PoseCmd::RecipeFill {
                    game: G.into(),
                    theme: T.into(),
                    write,
                    src: Some(src.clone()),
                },
                &paths,
            )
            .unwrap()
        };
        let call = |run: &std::path::Path| {
            pose::read(run, "R02")
                .unwrap()
                .approved_recipe
                .unwrap()
                .call
        };
        let o = fill(false);
        assert!(o.text.contains("R02: filled call"), "{}", o.text);
        assert_eq!(call(&src_run), pose::UNKNOWN);
        let o = fill(true);
        assert_eq!(o.json["place"], "source");
        assert_eq!(o.json["same_in_home"], json!(["R02"]));
        assert_eq!(call(&src_run), "enhance:R02@bb22");
        assert_eq!(call(&home), "enhance:R02@bb22");
        assert!(
            o.text.contains(&format!(
                "written in the theme's source, {}\nand the same in the home's run folder, {}: R02\nthe theme's source is in no git checkout, so there is nothing to land\n",
                src_run.join("poses").display(),
                home.display()
            )),
            "{}",
            o.text
        );
    }

    /// GitHub issue 129: a decision taken back does not return. A
    /// decision reaches the source only through the commit `keep --write`
    /// makes: taken out of the checkout before it landed, `keep --remove`
    /// clears the home's too, and no landing carries a `[kept]` table the
    /// source's record lacks. When HEAD has the decision, `--remove`
    /// takes it out of both and its commit removes it.
    #[test]
    fn a_decision_taken_back_does_not_return_and_remove_clears_the_home() {
        let d = tempfile::tempdir().unwrap();
        let (paths, games, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);
        copy_dir(&home, &src_run);
        repo(&games);

        // Written in both and committed, then taken out of the checkout
        // again (the commit undone).
        let o = keep_in(&paths, &src, &["R02"], false, true);
        assert!(o.json["commit"].is_string(), "{}", o.text);
        git(&games, &["reset", "-q", "--hard", "HEAD~"]);
        assert_eq!(pose::read(&src_run, "R02").unwrap().kept, None);
        assert!(pose::read(&home, "R02").unwrap().kept.is_some());
        // --remove clears the home's, though the source keeps none.
        let o = keep_in(&paths, &src, &["R02"], true, true);
        assert_eq!(o.json["home_alone"], json!(["R02"]));
        assert!(
            o.text.contains("taken back in the home's run folder alone, since the theme's source keeps no decision for it: R02\n"),
            "{}",
            o.text
        );
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        assert_eq!(o.json["commit"], serde_json::Value::Null);
        // A pose with a decision in neither place is still refused.
        let o = keep_in(&paths, &src, &["R02"], true, true);
        assert_eq!(o.exit, 1);

        // HEAD has the decision: --remove takes it out of both, and its
        // commit removes it from the repo.
        keep_in(&paths, &src, &["R02"], false, true);
        let o = keep_in(&paths, &src, &["R02"], true, true);
        assert_eq!(pose::read(&src_run, "R02").unwrap().kept, None);
        assert_eq!(pose::read(&home, "R02").unwrap().kept, None);
        assert!(o.json["commit"].is_string(), "{}", o.text);
        let (commits, clean) = log(&games);
        assert!(clean);
        assert_eq!(
            commits[0],
            "agame: alook's pose records, keep-removed of R02"
        );
    }

    /// GitHub issue 129: recipe-fill takes what the home's record of the
    /// same picture knows before anything else, so a fuller recipe in the
    /// home is not lost to the source's `unknown`, and in a real checkout
    /// it commits the change.
    #[test]
    fn recipe_fill_takes_the_homes_known_fields_and_loses_none() {
        let d = tempfile::tempdir().unwrap();
        let (paths, games, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);
        copy_dir(&home, &src_run);
        // The source's record of R02 knows less than the home's: no
        // settings and no task. The home's lacks what the source has: gp.
        let mut s2 = pose::read(&src_run, "R02").unwrap();
        {
            let a = s2.approved_recipe.as_mut().unwrap();
            a.settings = pose::Kept::unknown();
            a.task = pose::UNKNOWN.into();
            a.gp = "0.1.2".into();
        }
        pose::write(&src_run, &s2).unwrap();
        let mut h2 = pose::read(&home, "R02").unwrap();
        {
            let a = h2.approved_recipe.as_mut().unwrap();
            a.task = "task-of-the-home".into();
            a.gp = pose::UNKNOWN.into();
            a.settings = pose::Kept::Is(std::collections::BTreeMap::from([(
                "ratio".to_owned(),
                "3:4".to_owned(),
            )]));
        }
        pose::write(&home, &h2).unwrap();
        let known = h2.approved_recipe.clone().unwrap();
        assert!(!known.settings.is_unknown() && known.gp == pose::UNKNOWN);
        repo(&games);

        let o = super::run(
            &PoseCmd::RecipeFill {
                game: G.into(),
                theme: T.into(),
                write: true,
                src: Some(src.clone()),
            },
            &paths,
        )
        .unwrap();
        let s = pose::read(&src_run, "R02")
            .unwrap()
            .approved_recipe
            .unwrap();
        let h = pose::read(&home, "R02").unwrap().approved_recipe.unwrap();
        assert_eq!(s.settings, known.settings);
        assert_eq!(s.task, "task-of-the-home");
        assert_eq!(s.gp, "0.1.2");
        // The home's record: what it knew, and what the source knew.
        assert_eq!(h, s);
        // GitHub issue 276: committed in the real checkout, no patch. The
        // commit is the change: undone, the source is as it was.
        let (commits, clean) = log(&games);
        assert_eq!(
            commits,
            ["agame: alook's pose records, recipe-fill of R02", "tip"],
            "{}",
            o.text
        );
        assert!(clean, "{}", o.text);
        no_patch(&paths);
        assert!(o.json.get("patch").is_none() && o.json["commit"].is_string());
        git(&games, &["checkout", "-q", "HEAD~", "--", "agame"]);
        assert_eq!(pose::read(&src_run, "R02"), Some(s2));
        git(&games, &["checkout", "-q", "HEAD", "--", "agame"]);
        assert_eq!(
            pose::read(&src_run, "R02")
                .unwrap()
                .approved_recipe
                .unwrap(),
            s
        );
    }

    /// GitHub issue 129: a folder that holds no pose's record is no pose
    /// run, so it hides nothing of the home: an empty folder, and one with
    /// a dotfile only. A source with fewer approved poses than the home is
    /// still what is read, and each reader says so in one line. The
    /// ladder's Look counts a pose the folder read has no record of as
    /// not measured, never as done.
    #[test]
    fn an_empty_pose_run_hides_nothing_and_a_source_behind_the_home_says_so() {
        let d = tempfile::tempdir().unwrap();
        let (paths, games, src, home) = laid_out(d.path());
        let src_run = pose::source_run(&src);
        let home_poses = check_in(&paths, &src).json["poses"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(home_poses, 2);
        std::fs::create_dir_all(src_run.join("poses")).unwrap();
        for dot in [None, Some(".gitkeep"), Some("poses/.hidden.toml")] {
            if let Some(f) = dot {
                std::fs::write(src_run.join(f), "").unwrap();
            }
            assert!(!pose::has_source_run(&src));
            let o = check_in(&paths, &src);
            assert_eq!(o.json["place"], "home", "{dot:?}");
            assert_eq!(o.json["poses"].as_array().unwrap().len(), 2);
        }
        // Two approved in the home, one of them in the source.
        std::fs::remove_dir_all(&src_run).unwrap();
        copy_dir(&home, &src_run);
        std::fs::remove_file(pose::record_path(&src_run, "R02")).unwrap();
        let line = "the theme's source has 1 approved pose and the home's run folder has 2: the source is what is read, and 1 approved in the home only is not counted until the run is moved into the source (gp theme pose move GAME THEME --write)";
        let o = check_in(&paths, &src);
        assert_eq!(o.json["place"], "source");
        assert_eq!(o.json["poses"].as_array().unwrap().len(), 1);
        assert!(o.text.ends_with(&format!("{line}\n")), "{}", o.text);
        let theme_dir = games.join(G).join("themes").join(T).join("theme");
        let cat = crate::theme_catalogue::read(&paths, G, T, &theme_dir, &src, None).unwrap();
        assert_eq!(cat["source_behind"], line);
        let l = crate::theme_ladder::derive(&paths, &games, G, T, None).unwrap();
        assert!(l.read.iter().any(|r| r == line), "{:?}", l.read);
        let look = l.stages.iter().find(|s| s.key == "look").unwrap();
        assert!(
            look.notes.iter().any(|n| n
                == "1 pose has no record in the run folder read, so its look is not measured here: R02"),
            "{:?}",
            look.notes
        );
        // No pose's record that art.txt draws: nothing is known of a
        // look, and the stage is not measured.
        std::fs::remove_file(pose::record_path(&src_run, "R01")).unwrap();
        std::fs::write(src_run.join("poses/Z99.toml"), "cell = \"Z99\"\n").unwrap();
        let l = crate::theme_ladder::derive(&paths, &games, G, T, None).unwrap();
        let look = l.stages.iter().find(|s| s.key == "look").unwrap();
        assert!(!look.measured && !look.finished, "{look:?}");
        assert!(
            look.not_measured
                .starts_with("2 poses drawn by art.txt have no record in "),
            "{}",
            look.not_measured
        );
    }
}
