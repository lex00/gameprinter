//! `gp theme picture`: the picture record's commands (decision 11 of
//! GitHub issue 170, issue 213). `regenerate` makes one picture with a
//! record again from what its record keeps, a paid call; `snap` snaps a
//! candidate again from its kept raw output, with no call; `nudge`,
//! `upload`, `edit`, `edited` and `mark` change a candidate by hand with
//! no call (crate::theme_picture_hand).

use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;
use gp_evidence::Paths;

use crate::Outcome;

#[derive(Subcommand)]
pub enum PictureCmd {
    /// Make one picture with a record again from what its record keeps: a
    /// paid call (GitHub issue 179). An element made by a prompt is made
    /// again from its recorded prompt, references, model and seed, its
    /// steps run on the new picture, and it is kept as a candidate; each
    /// derived picture that takes from it is built again, and every
    /// picture is written old beside new to
    /// $GP_HOME/work/regenerate/GAME/THEME/ID/ before anything is kept. A
    /// pose is made again through the running gp serve's pose editor on
    /// its recorded model, unlocked first when approved. A change of the
    /// model's version since the record is said. A drawn, derived or
    /// adopted picture is refused. A picture with none yet (an element's
    /// record not approved and naming no model, a pose with no model,
    /// picture or candidate, a cell of the run's sheets with no record) gets its first, by the path GENERATE takes,
    /// on --model or the record's model (an element) or the run's kept
    /// enhance model (a pose). Nothing is approved and neither the
    /// record nor the theme is written. --dry-run prints the call and its
    /// cost and makes none. Example: gp theme picture regenerate mosshop
    /// hilltop barrel --dry-run
    Regenerate {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The picture's record: an element's id or a pose's cell.
        id: String,
        /// Print the call and its cost; make no call.
        #[arg(long)]
        dry_run: bool,
        /// Spend without asking on the terminal: the person paying has
        /// agreed to the dry run's cost.
        #[arg(long)]
        yes: bool,
        /// The theme's run folder, in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
        /// For a picture with none yet: its first call's model (default:
        /// an element's record's, a pose's run's kept enhance model).
        #[arg(long, value_name = "MODEL")]
        model: Option<String>,
        /// The API's address.
        #[arg(long, default_value = crate::theme_runway::API)]
        api: String,
        #[arg(long, default_value_t = 2000, hide = true)]
        poll_ms: u64,
    },
    /// Snap a candidate again from the raw output its call returned, to
    /// the theme's palette and pixel grid as they are now, with no call
    /// (GitHub issues 181 and 276). The snapped picture is a new candidate
    /// (origin snapped) with the candidate's recipe and the candidate it
    /// came from; an edit's is snapped inside its region alone. A
    /// candidate whose raw output was not kept is refused, and so is a
    /// theme that sets no palette or pixel_scale. Nothing is approved.
    /// Without --write, a list only. Example: gp theme picture snap
    /// mosshop hilltop barrel --candidate r2 --write
    #[command(hide = true)]
    Snap {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The pose's cell or the element's id.
        id: String,
        /// The candidate, by its sha256 or the start of it, or `rN` for
        /// its round (default: the newest).
        #[arg(long, value_name = "SHA")]
        candidate: Option<String>,
        /// Write the candidate. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// An element's run folder, where its raw outputs are kept, in
        /// place of $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// A candidate changed by hand, with no call (GitHub issue 142):
    /// nudge, upload, edit, edited and mark.
    #[command(flatten)]
    Hand(crate::theme_picture_hand::HandCmd),
}

pub(crate) fn run(cmd: &PictureCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        PictureCmd::Hand(h) => crate::theme_picture_hand::run(h, paths),
        PictureCmd::Snap {
            game,
            theme,
            id,
            candidate,
            write,
            run: element_run,
            src,
            theme_dir,
        } => {
            use crate::theme_picture_hand::{Subject, subject};
            use crate::theme_snap as snap;
            match subject(paths, game, theme, id, src.as_ref(), theme_dir.as_ref())? {
                Subject::Pose(run) => {
                    let s = match src {
                        Some(src) => {
                            let ground = gp_mcp::layers::ground_of(&run, id)
                                .unwrap_or(gp_mcp::layers::GROUNDS[0].1);
                            snap::settings_for(src, id, ground)
                        }
                        None => snap::for_run(&run, id),
                    };
                    snap::again_pose(&run, id, candidate.as_deref(), &snap::needed(s)?, *write)
                }
                Subject::Element(f) => {
                    let s = snap::settings_for(&f.src, id, gp_mcp::layers::GROUNDS[0].1);
                    let run = element_run
                        .clone()
                        .unwrap_or_else(|| gp_mcp::pose::run_dir(&paths.home, game, theme));
                    snap::again_element(
                        &f,
                        &run,
                        id,
                        candidate.as_deref(),
                        &snap::needed(s)?,
                        *write,
                    )
                }
            }
        }
        PictureCmd::Regenerate {
            game,
            theme,
            id,
            dry_run,
            yes,
            run,
            src,
            theme_dir,
            model,
            api,
            poll_ms,
        } => {
            let f = crate::theme_element::folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            crate::theme_regenerate::regenerate(
                &f,
                &crate::theme_regenerate::Regen {
                    game,
                    theme,
                    id,
                    dry_run: *dry_run,
                    yes: *yes,
                    run: run.as_deref(),
                    api,
                    poll_ms: *poll_ms,
                    person: crate::theme_generate::Person::here(),
                    model: model.as_deref(),
                },
                paths,
                None,
                None,
            )
        }
    }
}
