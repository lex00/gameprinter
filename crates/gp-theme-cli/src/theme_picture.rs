//! `gp theme picture`: the picture record's commands (decision 11 of
//! GitHub issue 170, issue 213). `regenerate` makes one picture with a
//! record again from what its record keeps, a paid call; `nudge`,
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
    /// adopted picture is refused. Nothing is approved and neither the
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
        /// The API's address.
        #[arg(long, default_value = crate::theme_runway::API)]
        api: String,
        #[arg(long, default_value_t = 2000, hide = true)]
        poll_ms: u64,
    },
    /// A candidate changed by hand, with no call (GitHub issue 142):
    /// nudge, upload, edit, edited and mark.
    #[command(flatten)]
    Hand(crate::theme_picture_hand::HandCmd),
}

pub(crate) fn run(cmd: &PictureCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        PictureCmd::Hand(h) => crate::theme_picture_hand::run(h, paths),
        PictureCmd::Regenerate {
            game,
            theme,
            id,
            dry_run,
            yes,
            run,
            src,
            theme_dir,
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
                },
                paths,
                None,
                None,
            )
        }
    }
}
