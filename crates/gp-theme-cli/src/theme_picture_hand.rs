//! `gp theme picture nudge|upload|edit|edited|mark`: a theme picture's
//! candidate changed by hand, with no call (GitHub issue 142). The pose
//! editor's NUDGE, UPLOAD, EDIT IN and MARK buttons call these, and an
//! agent runs the same commands through `gp_run`.
//!
//! A picture is a pose (a cell of the theme's pose run) or an element (a
//! prompt record of the theme's source folder), named by its id: a pose
//! when the run keeps one of that cell, else an element.
//!
//! | Command | A pose | An element |
//! |---|---|---|
//! | `nudge` | A new candidate, origin `nudge`, `from` the candidate and one `nudge` step | The candidate's own nudge, as `gp theme element nudge` |
//! | `upload` | A new candidate, origin `uploaded` | A new candidate built by the record's steps, origin `uploaded` |
//! | `edit` | The candidate's picture written for a pixel editor, with `gp-edit.json` | The same, of the candidate's kept picture |
//! | `edited` | The saved picture back as a candidate, origin `edited` | The same, built by the record's steps |
//! | `mark` | Numbered marks on a candidate, a request for changes the next call's words take in (`poses/CELL.marks.jsonl`) | Not for an element |
//!
//! The edit folder is `$GP_HOME/work/picture-edits/GAME/THEME/ID-SHA/`:
//! the picture as `ID.png` and `gp-edit.json` (`gp-picture-edit 1`: the
//! game, theme, id, kind, the candidate it came from, the editor and the
//! picture's sha256 as written), so a save comes back to the same
//! picture. Nothing is downloaded: the editor is found as `gp assets
//! open` finds it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_mcp::pose_hand::{self, Hand, HandStep, Mark};
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_element::{Folders, folders};

#[derive(Subcommand)]
pub enum HandCmd {
    /// Move and scale a candidate by hand, with no call. For a pose, a new
    /// candidate (origin nudge) is made from the candidate named, its
    /// solid pixels' box scaled --scale percent about its middle and the
    /// whole picture moved --by DX,DY pixels of the candidate's picture,
    /// what goes past an edge cut off; its line keeps the candidate it
    /// came from and the nudge as a step, so it is made again with no
    /// call. A nudged candidate named is nudged from its own source: the
    /// nudge given is the whole of it. For an element, as gp theme element
    /// nudge (its outputs' pixels). Without --write, a list only. Example:
    /// gp theme picture nudge moss-hop meadow R01 --candidate r3 --by 4,0
    /// --write
    Nudge {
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
        /// The move, right and down, in pixels of the candidate's picture
        /// (a pose) or of the output (an element).
        #[arg(long, value_name = "DX,DY", value_parser = parse_pair, allow_hyphen_values = true, default_value = "0,0")]
        by: [i32; 2],
        /// The scale of the solid pixels' box about its middle, in
        /// percent.
        #[arg(long, value_name = "PERCENT", default_value_t = 100)]
        scale: u32,
        /// Write the candidate. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Keep a PNG you give as a candidate (origin uploaded), with no call:
    /// for a pose a new line in its candidates, for an element (a prompt
    /// record) a candidate built by the record's steps. Nothing is
    /// approved. Without --write, a list only. Example: gp theme picture
    /// upload moss-hop meadow R01 --png ~/frog.png --write
    Upload {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The pose's cell or the element's id.
        id: String,
        /// The picture, a PNG.
        #[arg(long, value_name = "FILE")]
        png: PathBuf,
        /// Write the candidate. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Write a candidate's picture for a pixel editor: ID.png and
    /// gp-edit.json in a folder of the home's work area
    /// ($GP_HOME/work/picture-edits/GAME/THEME/ID-SHA, or --out). Save the
    /// picture over itself in the editor, then bring it back with gp theme
    /// picture edited DIR. With --open the editor is started on it when it
    /// is installed (GP_PIXELORAMA, GP_ASEPRITE or GP_LIBRESPRITE, the
    /// PATH, the usual application folders); nothing is downloaded. An
    /// agent's --open is refused (GP_CALLER, AI_AGENT or CLAUDECODE set):
    /// it would start an editor on the person's screen.
    /// Example: gp theme picture edit moss-hop meadow R01 --candidate r3
    Edit {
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
        /// The editor: pixelorama, aseprite or libresprite.
        #[arg(long, default_value = "pixelorama")]
        editor: String,
        /// Start the editor on the picture.
        #[arg(long)]
        open: bool,
        /// The folder to write, in place of the work area's.
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
    /// Bring a picture saved in a pixel editor back as a candidate (origin
    /// edited), from the folder gp theme picture edit wrote: its line keeps
    /// the candidate it was opened from and the editor. A picture not
    /// changed since it was written is refused. Without --write, a list
    /// only. Example: gp theme picture edited
    /// ~/.gameprinter/work/picture-edits/moss-hop/meadow/R01-1a2b3c4d5e6f
    /// --write
    Edited {
        /// The folder gp theme picture edit wrote.
        dir: PathBuf,
        /// Write the candidate. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's theme/ folder, in place of GAME/themes/THEME/theme.
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
    },
    /// Numbered marks on a pose's candidate, each a point or a box with a
    /// note: a request for changes kept in the pose's run
    /// (poses/CELL.marks.jsonl), whose words the pose's next call sends
    /// after its prompt, until a call has made a candidate since. With no
    /// --mark, --words or --clear it shows the open request. Without
    /// --write, a list only. Example: gp theme picture mark moss-hop meadow
    /// R01 --candidate r3 --mark "40,12: the hat is too tall" --mark
    /// "30,80,40,30: boots, not shoes" --write
    Mark {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// The pose's cell.
        cell: String,
        /// The candidate marked, by its sha256 or the start of it, or `rN`
        /// for its round (default: the newest).
        #[arg(long, value_name = "SHA")]
        candidate: Option<String>,
        /// One mark, numbered in the order given: `X,Y: NOTE` for a point
        /// or `X,Y,W,H: NOTE` for a box, in the candidate's own pixels.
        #[arg(long = "mark", value_name = "AT: NOTE")]
        marks: Vec<String>,
        /// Words for the whole picture.
        #[arg(long)]
        words: Option<String>,
        /// Take the open request back: the next call sends no marks.
        #[arg(long, conflicts_with_all = ["marks", "words"])]
        clear: bool,
        /// Write the request. Without it, a list only.
        #[arg(long)]
        write: bool,
        /// The theme's source folder, in place of GAME/themes/THEME-src.
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
}

fn parse_pair(s: &str) -> Result<[i32; 2], String> {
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

pub(crate) fn run(cmd: &HandCmd, paths: &Paths) -> Result<Outcome> {
    run_as(cmd, paths, &|k| std::env::var_os(k))
}

/// Why `edit --open` is refused for an agent: it would start an editor on
/// the person's screen, unasked (GitHub issue 276). None for a person.
pub(crate) fn open_refused(var: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<String> {
    let k = crate::theme_generate::agent_caller(var)?;
    Some(format!(
        "--open starts a pixel editor on the person's screen, and an agent runs this ({k} is set), so nothing was written or opened. Run it without --open: it writes the picture and names its folder. Then tell the person the folder, so they open the picture in their editor themselves (or run this with --open at their own terminal), or they use EDIT IN on the page; gp theme picture edited DIR --write brings it back"
    ))
}

/// [`run`], with `var` read for who runs it.
fn run_as(
    cmd: &HandCmd,
    paths: &Paths,
    var: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<Outcome> {
    match cmd {
        HandCmd::Nudge {
            game,
            theme,
            id,
            candidate,
            by,
            scale,
            write,
            src,
            theme_dir,
        } => match subject(paths, game, theme, id, src.as_ref(), theme_dir.as_ref())? {
            Subject::Pose(run) => pose_nudge(&run, id, candidate.as_deref(), *by, *scale, *write),
            Subject::Element(f) => {
                let want = match candidate {
                    Some(c) => c.clone(),
                    None => element_newest(&f, id)?,
                };
                let mut o = crate::theme_element_item::nudge(
                    &f,
                    id,
                    &want,
                    gp_mcp::element::Nudge {
                        by: *by,
                        scale: *scale,
                    },
                    *write,
                )?;
                if *write
                    && let Some(g) = crate::theme_element_grow::grow_to_keep(&f, id, &want, &[])?
                {
                    o.text.push_str(&g.text);
                    o.json["grown"] = g.json;
                }
                Ok(o)
            }
        },
        HandCmd::Upload {
            game,
            theme,
            id,
            png,
            write,
            src,
            theme_dir,
        } => {
            let bytes = fs::read(png).with_context(|| png.display().to_string())?;
            let name = png
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match subject(paths, game, theme, id, src.as_ref(), theme_dir.as_ref())? {
                Subject::Pose(run) => pose_add(
                    &run,
                    id,
                    &bytes,
                    pose_hand::ORIGIN_UPLOADED,
                    None,
                    &name,
                    *write,
                ),
                Subject::Element(f) => crate::theme_element_item::add_by_hand(
                    &f,
                    id,
                    &bytes,
                    pose_hand::ORIGIN_UPLOADED,
                    "",
                    &name,
                    *write,
                ),
            }
        }
        HandCmd::Edit {
            game,
            theme,
            id,
            candidate,
            editor,
            open,
            out,
            src,
        } => {
            if *open && let Some(why) = open_refused(var) {
                bail!("{why}");
            }
            let o = edit_out(
                paths,
                game,
                theme,
                id,
                candidate.as_deref(),
                editor,
                out.as_deref(),
                src.as_ref(),
            )?;
            if *open {
                let dir = PathBuf::from(o.json["dir"].as_str().unwrap_or_default());
                let opened = open_editor(&dir)?;
                let mut o = o;
                o.text.push_str(&opened);
                o.text.push('\n');
                o.json["opened"] = json!(opened);
                return Ok(o);
            }
            Ok(o)
        }
        HandCmd::Edited {
            dir,
            write,
            theme_dir,
        } => edited(paths, dir, theme_dir.as_ref(), *write),
        HandCmd::Mark {
            game,
            theme,
            cell,
            candidate,
            marks,
            words,
            clear,
            write,
            src,
        } => {
            crate::theme_pose::seeded(paths, game, theme, src.as_ref());
            let run = pose::run_dir(&paths.home, game, theme);
            if *clear {
                return mark_clear(&run, cell, "cli", *write);
            }
            if marks.is_empty() && words.as_deref().is_none_or(|w| w.trim().is_empty()) {
                return Ok(mark_show(&run, cell));
            }
            let parsed = marks
                .iter()
                .enumerate()
                .map(|(i, m)| parse_mark(i as u32 + 1, m))
                .collect::<Result<Vec<_>>>()?;
            mark(
                &run,
                cell,
                candidate.as_deref(),
                parsed,
                words.as_deref().unwrap_or(""),
                "cli",
                *write,
            )
        }
    }
}

/// What a picture's id names.
pub(crate) enum Subject {
    /// A pose, with the home's run folder of the theme.
    Pose(PathBuf),
    /// An element record, with the theme's folders.
    Element(Folders),
}

/// The picture `id` is: a pose when the theme's run keeps one of that
/// cell (its record or candidates), else an element record of the source.
pub(crate) fn subject(
    paths: &Paths,
    game: &str,
    theme: &str,
    id: &str,
    src: Option<&PathBuf>,
    theme_dir: Option<&PathBuf>,
) -> Result<Subject> {
    crate::theme_pose::seeded(paths, game, theme, src);
    let run = pose::run_dir(&paths.home, game, theme);
    if pose::record_path(&run, id).is_file() || pose::candidates_path(&run, id).is_file() {
        return Ok(Subject::Pose(run));
    }
    let f = folders(game, theme, theme_dir, src)?;
    if gp_mcp::element::read(&f.src, id).is_ok() {
        return Ok(Subject::Element(f));
    }
    bail!(
        "{id} is neither a pose of {game}/{theme}'s run ({}) nor an element record of {}",
        run.display(),
        f.src.display()
    )
}

fn element_newest(f: &Folders, id: &str) -> Result<String> {
    gp_mcp::element::candidates(&f.src, id)
        .last()
        .map(|c| c.sha256.clone())
        .ok_or_else(|| anyhow!("element {id} has no candidate yet"))
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

/// A pose's candidate moved and scaled by hand: a new candidate made from
/// the named one's source (a nudged candidate's own `from`), with the
/// nudge as its one step. A nudge of nothing gives the source back.
pub fn pose_nudge(
    run: &Path,
    cell: &str,
    candidate: Option<&str>,
    by: [i32; 2],
    scale: u32,
    write: bool,
) -> Result<Outcome> {
    let n = gp_mcp::element::Nudge { by, scale };
    if let Some(why) = n.problem() {
        bail!("the nudge: {why}");
    }
    let named = pose_hand::named(run, cell, candidate).map_err(|e| anyhow!("{e}"))?;
    let root = pose_hand::nudge_root(run, cell, &named);
    if n.some().is_none() {
        return Ok(Outcome::ok(
            json!({"cell": cell, "candidate": root.sha256, "round": root.round, "nudge": null, "written": false}),
            format!(
                "{cell}: no nudge: candidate r{} {} as it was made\n",
                root.round,
                short(&root.sha256)
            ),
        ));
    }
    let file = pose::picture(run, cell, &root.sha256);
    let img = Rgba::load(&file).map_err(|_| {
        anyhow!(
            "{cell}'s candidate r{} has no picture here: {} is not there",
            root.round,
            file.display()
        )
    })?;
    let moved = crate::theme_ops::nudge(&img, by, scale);
    let hand = Hand {
        origin: pose_hand::ORIGIN_NUDGE.to_owned(),
        from: Some(root.clone()),
        steps: vec![HandStep::Nudge { by, scale }],
        file: String::new(),
    };
    let says = format!(
        "{cell}: candidate r{} {} moved {},{} and scaled {scale}%",
        root.round,
        short(&root.sha256),
        by[0],
        by[1]
    );
    finish(run, cell, &moved.png(), &hand, says, write)
}

/// A picture kept as a pose's candidate by hand: an upload, or a save
/// from a pixel editor (`from` the candidate it was opened from).
pub fn pose_add(
    run: &Path,
    cell: &str,
    bytes: &[u8],
    origin: &str,
    from: Option<pose::Candidate>,
    file: &str,
    write: bool,
) -> Result<Outcome> {
    let img = Rgba::from_png(bytes).map_err(|e| anyhow!("that is no PNG gp reads: {e}"))?;
    let says = format!(
        "{cell}: a picture {} by {}, {origin}{}",
        img.width,
        img.height,
        if file.is_empty() {
            String::new()
        } else {
            format!(" ({file})")
        }
    );
    let hand = Hand {
        origin: origin.to_owned(),
        from,
        steps: Vec::new(),
        file: file.to_owned(),
    };
    finish(run, cell, bytes, &hand, says, write)
}

fn finish(
    run: &Path,
    cell: &str,
    bytes: &[u8],
    hand: &Hand,
    says: String,
    write: bool,
) -> Result<Outcome> {
    let mut text = says + "\n";
    if !write {
        if pose::approved(run, cell) {
            text.push_str("it is approved, so locked: UNLOCK it first\n");
        }
        text.push_str("nothing was written: give --write\n");
        return Ok(Outcome::ok(
            json!({"cell": cell, "origin": hand.origin, "from": hand.from.as_ref().map(|c| &c.sha256), "steps": hand.steps, "written": false}),
            text,
        ));
    }
    let c = pose_hand::add(run, cell, bytes, hand).map_err(|e| anyhow!("{e}"))?;
    text.push_str(&format!(
        "written: candidate r{} {}, origin {}, with no call; APPROVE takes it\n",
        c.round,
        short(&c.sha256),
        c.origin
    ));
    Ok(Outcome::ok(
        json!({"cell": cell, "candidate": c.sha256, "round": c.round, "origin": c.origin, "from": c.from, "steps": c.steps, "written": true}),
        text,
    ))
}

/// The edit folder's own file.
pub(crate) const TRIP_FILE: &str = "gp-edit.json";
/// Its format.
const TRIP_FORMAT: &str = "gp-picture-edit 1";

/// What `gp theme picture edit` wrote, so a save comes back to its
/// picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Trip {
    pub format: String,
    pub game: String,
    pub theme: String,
    pub id: String,
    /// `pose` or `element`.
    pub kind: String,
    /// The candidate it was opened from.
    pub from: String,
    pub editor: String,
    /// The picture's file in the folder.
    pub file: String,
    /// The picture's sha256 as written.
    pub sha256: String,
    /// The theme's source folder, when one was named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<PathBuf>,
}

/// The editors a picture can be opened in.
const EDITORS: [&str; 3] = ["pixelorama", "aseprite", "libresprite"];

/// Writes a candidate's picture and the trip file for a pixel editor.
#[allow(clippy::too_many_arguments)]
pub fn edit_out(
    paths: &Paths,
    game: &str,
    theme: &str,
    id: &str,
    candidate: Option<&str>,
    editor: &str,
    out: Option<&Path>,
    src: Option<&PathBuf>,
) -> Result<Outcome> {
    if !EDITORS.contains(&editor) {
        bail!("{editor} is no editor gp opens: {}", EDITORS.join(", "));
    }
    let (kind, from, bytes) = match subject(paths, game, theme, id, src, None)? {
        Subject::Pose(run) => {
            let c = pose_hand::named(&run, id, candidate).map_err(|e| anyhow!("{e}"))?;
            let f = pose::picture(&run, id, &c.sha256);
            let b = fs::read(&f).with_context(|| format!("{id}'s picture {}", f.display()))?;
            ("pose", c.sha256, b)
        }
        Subject::Element(f) => {
            let all = gp_mcp::element::candidates(&f.src, id);
            let want = match candidate {
                Some(c) => c.to_owned(),
                None => element_newest(&f, id)?,
            };
            let c = crate::theme_element_item::candidate_named(&all, id, &want)?;
            let k = gp_mcp::element::kept_path(&f.src, &c.sha256);
            let b = fs::read(&k).with_context(|| format!("{id}'s picture {}", k.display()))?;
            ("element", c.sha256.clone(), b)
        }
    };
    let dir = out.map_or_else(
        || {
            paths
                .home
                .join("work")
                .join("picture-edits")
                .join(pose::safe(game))
                .join(pose::safe(theme))
                .join(format!("{}-{}", pose::safe(id), short(&from)))
        },
        Path::to_path_buf,
    );
    fs::create_dir_all(&dir).with_context(|| dir.display().to_string())?;
    let file = format!("{}.png", pose::safe(id));
    let pic = dir.join(&file);
    fs::write(&pic, &bytes).with_context(|| pic.display().to_string())?;
    let trip = Trip {
        format: TRIP_FORMAT.to_owned(),
        game: game.to_owned(),
        theme: theme.to_owned(),
        id: id.to_owned(),
        kind: kind.to_owned(),
        from: from.clone(),
        editor: editor.to_owned(),
        file: file.clone(),
        sha256: gp_mcp::element::sha_of(&bytes),
        src: src.cloned(),
    };
    let t = dir.join(TRIP_FILE);
    fs::write(&t, serde_json::to_string_pretty(&trip)? + "\n")
        .with_context(|| t.display().to_string())?;
    Ok(Outcome::ok(
        json!({"dir": dir, "file": pic, "id": id, "kind": kind, "from": from, "editor": editor}),
        format!(
            "{id}: candidate {} written for {editor} as {}\nsave it over itself in the editor, then: gp theme picture edited {} --write\n",
            short(&from),
            pic.display(),
            dir.display()
        ),
    ))
}

/// Starts the trip's editor on its picture, when it is installed. Says
/// what happened in a sentence.
pub fn open_editor(dir: &Path) -> Result<String> {
    let trip = read_trip(dir)?;
    let pic = dir.join(&trip.file);
    let Some(exe) = gp_cli_kit::editors::find_editor(&trip.editor) else {
        return Ok(format!(
            "{} is not installed here (GP_{} names it): open {} in your editor yourself",
            trip.editor,
            trip.editor.to_uppercase(),
            pic.display()
        ));
    };
    std::process::Command::new(&exe)
        .arg(&pic)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", exe.display()))?;
    Ok(format!("{} opened on {}", trip.editor, pic.display()))
}

pub(crate) fn read_trip(dir: &Path) -> Result<Trip> {
    let t = dir.join(TRIP_FILE);
    let text = fs::read_to_string(&t)
        .with_context(|| format!("{} (gp theme picture edit writes it)", t.display()))?;
    let trip: Trip = serde_json::from_str(&text).with_context(|| t.display().to_string())?;
    if trip.format != TRIP_FORMAT {
        bail!(
            "{}: its format is {}, not {TRIP_FORMAT}",
            t.display(),
            trip.format
        );
    }
    Ok(trip)
}

/// A picture saved in a pixel editor, back as a candidate.
pub fn edited(
    paths: &Paths,
    dir: &Path,
    theme_dir: Option<&PathBuf>,
    write: bool,
) -> Result<Outcome> {
    let trip = read_trip(dir)?;
    let pic = dir.join(&trip.file);
    let bytes = fs::read(&pic).with_context(|| pic.display().to_string())?;
    if gp_mcp::element::sha_of(&bytes) == trip.sha256 {
        bail!(
            "{} is as it was written: save it in {} first",
            pic.display(),
            trip.editor
        );
    }
    match subject(
        paths,
        &trip.game,
        &trip.theme,
        &trip.id,
        trip.src.as_ref(),
        theme_dir,
    )? {
        Subject::Pose(run) => {
            let from = pose::candidates(&run, &trip.id)
                .into_iter()
                .find(|c| c.sha256 == trip.from);
            pose_add(
                &run,
                &trip.id,
                &bytes,
                pose_hand::ORIGIN_EDITED,
                from,
                &trip.editor,
                write,
            )
        }
        Subject::Element(f) => crate::theme_element_item::add_by_hand(
            &f,
            &trip.id,
            &bytes,
            pose_hand::ORIGIN_EDITED,
            &trip.from,
            &trip.editor,
            write,
        ),
    }
}

/// One `--mark`: `X,Y: NOTE` or `X,Y,W,H: NOTE`.
fn parse_mark(n: u32, s: &str) -> Result<Mark> {
    let (at, note) = s
        .split_once(':')
        .ok_or_else(|| anyhow!("mark {n}, {s:?}: say X,Y: NOTE or X,Y,W,H: NOTE"))?;
    let nums = at
        .split(',')
        .map(|v| v.trim().parse::<u32>())
        .collect::<Result<Vec<u32>, _>>()
        .map_err(|_| anyhow!("mark {n}, {s:?}: {at:?} is not whole numbers"))?;
    let (at, area) = match nums.as_slice() {
        [x, y] => (Some([*x, *y]), None),
        [x, y, w, h] => (None, Some([*x, *y, *w, *h])),
        _ => bail!("mark {n}, {s:?}: two numbers for a point, four for a box"),
    };
    Ok(Mark {
        n,
        at,
        area,
        note: note.trim().to_owned(),
    })
}

/// Marks a pose's candidate: a request for changes its next call takes in.
pub fn mark(
    run: &Path,
    cell: &str,
    candidate: Option<&str>,
    marks: Vec<Mark>,
    words: &str,
    by: &str,
    write: bool,
) -> Result<Outcome> {
    let c = pose_hand::named(run, cell, candidate).map_err(|e| anyhow!("{e}"))?;
    let size = Rgba::size_of(&pose::picture(run, cell, &c.sha256))
        .ok()
        .map(|(w, h)| [w, h]);
    let r = pose_hand::request(cell, &c, size, marks, words, by);
    if let Some(why) = r.problem() {
        bail!("{cell}: {why}");
    }
    let said = pose_hand::words_of(&r);
    let mut text = format!(
        "{cell}: {} mark(s) on candidate r{} {}; the next call adds:{said}",
        r.marks.len(),
        c.round,
        short(&c.sha256)
    );
    if write {
        pose_hand::add_request(run, &r).map_err(|e| anyhow!("{e}"))?;
        text.push_str(&format!(
            "written: {}\n",
            pose_hand::marks_path(run, cell).display()
        ));
    } else {
        text.push_str("nothing was written: give --write\n");
    }
    Ok(Outcome::ok(
        json!({"cell": cell, "request": r, "words": said, "written": write}),
        text,
    ))
}

pub fn mark_clear(run: &Path, cell: &str, by: &str, write: bool) -> Result<Outcome> {
    let Some(open) = pose_hand::open(run, cell) else {
        return Ok(Outcome::ok(
            json!({"cell": cell, "open": null, "written": false}),
            format!("{cell}: no request for changes is open\n"),
        ));
    };
    let cleared = pose_hand::Request {
        at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64),
        kind: pose_hand::REQUEST_CLEARED.to_owned(),
        cell: cell.to_owned(),
        pictures: Vec::new(),
        size: None,
        marks: Vec::new(),
        words: String::new(),
        by: by.to_owned(),
    };
    if write {
        pose_hand::add_request(run, &cleared).map_err(|e| anyhow!("{e}"))?;
    }
    Ok(Outcome::ok(
        json!({"cell": cell, "cleared": open, "written": write}),
        format!(
            "{cell}: the request of {} mark(s) {}\n",
            open.marks.len(),
            if write {
                "is taken back: the next call sends none"
            } else {
                "would be taken back: give --write"
            }
        ),
    ))
}

fn mark_show(run: &Path, cell: &str) -> Outcome {
    match pose_hand::open(run, cell) {
        Some(r) => {
            let w = pose_hand::words_of(&r);
            Outcome::ok(
                json!({"cell": cell, "open": r, "words": w}),
                format!("{cell}: the next call adds:{w}"),
            )
        }
        None => Outcome::ok(
            json!({"cell": cell, "open": null}),
            format!("{cell}: no request for changes is open\n"),
        ),
    }
}

/// The open request of a pose for its page: the request and the words its
/// next call adds, or null.
pub fn open_view(run: &Path, cell: &str) -> Value {
    match pose_hand::open(run, cell) {
        Some(r) => json!({"request": r, "words": pose_hand::words_of(&r)}),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, at: (u32, u32)) -> Vec<u8> {
        let mut p = Rgba::new(w, h);
        p.set(at.0, at.1, [200, 10, 10, 255]);
        p.png()
    }

    fn paths(home: &Path) -> Paths {
        Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home: home.to_path_buf(),
        }
    }

    fn made(run: &Path, cell: &str, bytes: &[u8]) -> pose::Candidate {
        let d = run.join("in");
        fs::create_dir_all(&d).unwrap();
        let f = d.join("made.png");
        fs::write(&f, bytes).unwrap();
        pose::add_candidate(
            run,
            cell,
            &f,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "A frog.",
                refs: Vec::new(),
            },
        )
        .unwrap()
    }

    #[test]
    fn a_pose_is_moved_one_pixel_and_kept_with_no_call() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        let base = made(&run, "R01", &png(8, 8, (2, 2)));
        let o = pose_nudge(&run, "R01", None, [1, 0], 100, false).unwrap();
        assert_eq!(o.json["written"], false);
        assert_eq!(pose::candidates(&run, "R01").len(), 1);
        let o = pose_nudge(&run, "R01", Some("r1"), [1, 0], 100, true).unwrap();
        let all = pose::candidates(&run, "R01");
        assert_eq!(all.len(), 2);
        let c = &all[1];
        assert_eq!(o.json["candidate"], json!(c.sha256));
        assert_eq!(
            (c.origin.as_str(), c.from.as_str()),
            ("nudge", base.sha256.as_str())
        );
        assert_eq!(
            c.steps,
            vec![HandStep::Nudge {
                by: [1, 0],
                scale: 100
            }]
        );
        // Its picture is the source's, one pixel right.
        let pic = Rgba::load(&pose::picture(&run, "R01", &c.sha256)).unwrap();
        assert_eq!(pic.get(3, 2)[3], 255);
        assert_eq!(pic.get(2, 2)[3], 0);
        // A nudge of the nudged one is from its source, the whole of it.
        pose_nudge(&run, "R01", Some("r2"), [2, 0], 100, true).unwrap();
        let all = pose::candidates(&run, "R01");
        assert_eq!(all[2].from, base.sha256);
        let pic = Rgba::load(&pose::picture(&run, "R01", &all[2].sha256)).unwrap();
        assert_eq!(pic.get(4, 2)[3], 255);
        // Back to nothing is the source again, with nothing written.
        let o = pose_nudge(&run, "R01", Some("r3"), [0, 0], 100, true).unwrap();
        assert_eq!(o.json["candidate"], json!(base.sha256));
        assert_eq!(pose::candidates(&run, "R01").len(), 3);
    }

    #[test]
    fn a_picture_goes_to_an_editor_and_comes_back_as_a_candidate() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let run = pose::run_dir(&p.home, "moss-hop", "meadow");
        let base = made(&run, "R01", &png(8, 8, (2, 2)));
        let out = d.path().join("edit");
        let o = edit_out(
            &p,
            "moss-hop",
            "meadow",
            "R01",
            None,
            "pixelorama",
            Some(&out),
            Some(&d.path().join("src")),
        )
        .unwrap();
        assert_eq!(o.json["from"], json!(base.sha256));
        let trip = read_trip(&out).unwrap();
        assert_eq!((trip.kind.as_str(), trip.id.as_str()), ("pose", "R01"));
        // Not saved yet: refused.
        assert!(edited(&p, &out, None, true).is_err());
        fs::write(out.join("R01.png"), png(8, 8, (5, 5))).unwrap();
        let o = edited(&p, &out, None, true).unwrap();
        assert_eq!(o.json["origin"], "edited");
        let all = pose::candidates(&run, "R01");
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[1].from.as_str(), all[1].file.as_str()),
            (base.sha256.as_str(), "pixelorama")
        );
    }

    /// GitHub issue 276: an agent's `edit --open` is refused before
    /// anything is written, and says what to use instead; a person's is
    /// not refused.
    #[test]
    fn an_agents_edit_open_is_refused_and_says_what_to_use() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let run = pose::run_dir(&p.home, "moss-hop", "meadow");
        made(&run, "R01", &png(8, 8, (2, 2)));
        let out = d.path().join("edit");
        let cmd = HandCmd::Edit {
            game: "moss-hop".into(),
            theme: "meadow".into(),
            id: "R01".into(),
            candidate: None,
            editor: "pixelorama".into(),
            open: true,
            out: Some(out.clone()),
            src: Some(d.path().join("src")),
        };
        let agent = |k: &str| (k == "GP_CALLER").then(|| std::ffi::OsString::from("mcp"));
        let Err(e) = run_as(&cmd, &p, &agent) else {
            panic!("an agent's --open went on")
        };
        let e = e.to_string();
        assert!(
            e.starts_with("--open starts a pixel editor on the person's screen, and an agent runs this (GP_CALLER is set), so nothing was written or opened. Run it without --open")
                && e.contains("gp theme picture edited DIR --write"),
            "{e}"
        );
        assert!(!out.exists());
        // A person at a terminal: not refused.
        assert_eq!(open_refused(&|_| None), None);
        // Without --open the agent's edit writes the folder, as before.
        let cmd = HandCmd::Edit {
            game: "moss-hop".into(),
            theme: "meadow".into(),
            id: "R01".into(),
            candidate: None,
            editor: "pixelorama".into(),
            open: false,
            out: Some(out.clone()),
            src: Some(d.path().join("src")),
        };
        run_as(&cmd, &p, &agent).unwrap();
        assert!(out.join("R01.png").is_file());
    }

    #[test]
    fn marks_are_parsed_and_kept_for_the_next_call() {
        assert_eq!(
            parse_mark(1, "4,5: too tall").unwrap(),
            Mark {
                n: 1,
                at: Some([4, 5]),
                area: None,
                note: "too tall".into()
            }
        );
        assert_eq!(
            parse_mark(2, "1,2,3,4:boots").unwrap().area,
            Some([1, 2, 3, 4])
        );
        assert!(parse_mark(3, "1,2,3: x").is_err());
        assert!(parse_mark(3, "no place").is_err());
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        made(&run, "R01", &png(9, 9, (2, 2)));
        let marks = vec![parse_mark(1, "1,1: the hat").unwrap()];
        mark(&run, "R01", None, marks, "", "cli", true).unwrap();
        assert!(
            open_view(&run, "R01")["words"]
                .as_str()
                .unwrap()
                .contains("1. at the top left: the hat.")
        );
        mark_clear(&run, "R01", "cli", true).unwrap();
        assert_eq!(open_view(&run, "R01"), Value::Null);
    }
}
