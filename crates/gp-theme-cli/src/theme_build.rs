//! `gp theme build GAME THEME` (GitHub issues 208 and 207): a theme's
//! built files made from its records (gp-theme-records' `build`).
//!
//! - Without a flag it makes art.txt from the actors, the rooms and the
//!   theme's own lines, and look.txt from the package and the sound
//!   files there, and says what would change; `--write` writes them. The art folders are not made:
//!   each file art.txt draws must be there, and the build names one that
//!   is not. A picture art.txt draws with no transform must be made at its
//!   box times the look's scale, since the page smooths one that is not and
//!   the tools take its nearest pixel (GitHub issue 404): the build names
//!   each that is not, with its size and the size it must be, and
//!   `--resize` makes it that size by the nearest pixel, as the tools
//!   already paint it (`--write` writes it). A sequence's picture a `#+
//!   made_at` line says is made smaller is held to that part of it
//!   ([`made_at`]; GitHub issue 448).
//! - `--check` makes them and compares them with the theme's, and exits 1
//!   when one differs, a drawn file is missing or not at its size, or a
//!   side file
//!   (made-from.txt, frame-checks.txt) is back. The games repo's commit
//!   hook runs it on each theme a commit touches. A theme with no build
//!   plan passes: nothing builds it yet.
//! - `--convert webp` or `png` writes the pictures art.txt draws again in
//!   that format and changes their names where art.txt and the records say
//!   them ([`convert`]; GitHub issue 379).
//! - `--take` cuts the theme's art.txt and side files onto its records:
//!   each line on the record it is about, the plan keeping their order,
//!   refused unless the records make the same bytes again. With `--write`
//!   it writes the records and takes the side files away. A tool that
//!   wrote art.txt or a side file (a fit in the theme itself) is taken
//!   onto the records this way.
//!
//! The side facts are read through [`side_text`]: the file where a theme
//! still has it, else the lines its records hold, so every reader of
//! made-from.txt and frame-checks.txt reads the same facts once the files
//! are gone. [`put_side_files`] writes them into a copy of the theme (the
//! page's), whose tools read and write them as files.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use gp_theme_records::actor::{self, Actor};
use gp_theme_records::behaviour::{self, Behaviour};
use gp_theme_records::build::{self, Records, Stream};
use gp_theme_records::room::{self, Room};
use gp_theme_records::theme::{self, Settings};
use serde_json::json;

use crate::Outcome;

mod convert;
mod made_at;
mod pack;

#[derive(Args)]
pub struct BuildArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    pub theme: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// Make the built files and compare them with the theme's: exit 1
    /// when one differs, a file art.txt draws is missing, a picture drawn
    /// with no transform is not its box times the scale, or made-from.txt
    /// or frame-checks.txt is there. Writes nothing.
    #[arg(long, conflicts_with_all = ["take", "write"])]
    pub check: bool,
    /// Make each picture art.txt draws with no transform its box times the
    /// scale, by the nearest pixel, as the tools paint it now (the page
    /// smoothed it). Without --write it says which and to what size. A
    /// picture drawn at two sizes is left: it needs a picture for each. A
    /// sequence's picture a `#+ made_at` line says is made smaller is made
    /// that part of it, the mean of the pixels it covers.
    #[arg(long, conflicts_with_all = ["take", "check"])]
    pub resize: bool,
    /// Cut the theme's art.txt, made-from.txt and frame-checks.txt onto
    /// its records (actors, rooms, the theme's settings), refused unless
    /// the records make the same bytes again. Without --write it says
    /// what it would put where.
    #[arg(long)]
    pub take: bool,
    /// Write the pictures art.txt draws again as `webp` (lossy, alpha
    /// kept) or `png`, and change their names in art.txt and the theme's
    /// records. Without --write it lists each file's size before and after
    /// and the total. Made from a PNG only: a picture that is already a
    /// lossy WebP is refused. A picture whose hash a record keeps is left.
    #[arg(long, value_name = "FORMAT", value_parser = ["webp", "png"], conflicts_with_all = ["take", "check", "resize"])]
    pub convert: Option<String>,
    /// Write each pose sequence's pictures (its `#+ play` lines') as one
    /// file, `art/packs/ENTITY.NAME.pack`, which a page reads with one
    /// request in place of one a picture, and name it in art.txt (`#+ pack
    /// ENTITY NAME FILE`). The pictures stay. Without --write it lists
    /// each pack's pictures and size.
    #[arg(long, conflicts_with_all = ["take", "check", "resize", "convert"])]
    pub pack: bool,
    /// With --convert webp: the quality, 0 to 100 (default: the theme's
    /// `picture_quality`, else 80).
    #[arg(long, requires = "convert", value_parser = clap::value_parser!(u8).range(0..=100))]
    pub quality: Option<u8>,
    /// Write: the built art.txt and look.txt, with --take the records
    /// (and the side files taken away), or with --convert the pictures.
    #[arg(long)]
    pub write: bool,
}

/// A theme's folders.
pub(crate) struct Folders {
    /// GAME/themes/THEME.
    pub root: PathBuf,
    /// Its `theme/` folder, the built package's files.
    pub dir: PathBuf,
    /// GAME/themes/THEME-src.
    pub src: PathBuf,
}

/// The folders of the theme whose `theme/` folder is `dir`, when its
/// source folder is beside it.
pub(crate) fn folders_of(dir: &Path) -> Option<Folders> {
    if dir.file_name()? != "theme" {
        return None;
    }
    let root = dir.parent()?.to_path_buf();
    let name = root.file_name()?.to_str()?.to_owned();
    let src = root.parent()?.join(format!("{name}-src"));
    src.is_dir().then(|| Folders {
        root,
        dir: dir.to_path_buf(),
        src,
    })
}

/// A theme's records as a build reads them.
pub(crate) struct Loaded {
    pub settings: Settings,
    /// As their files hold them.
    pub actors: Vec<Actor>,
    /// With their sprites made whole (actor::resolve), to find whose a
    /// sprite is.
    pub resolved: Vec<Actor>,
    pub rooms: Vec<Room>,
    /// The actors' behaviours (`THEME-src/behaviours`): their lines are
    /// made from them.
    pub behaviours: Vec<Behaviour>,
    /// The game's data layer the build plan names (`data` in [build];
    /// GitHub issue 296): `GAME/data/SET.toml`, the game's folder being
    /// the one that holds `themes/`.
    pub data: Option<gp_theme_records::data::Data>,
    /// The view the build plan names (`view` in [build]) and the theme's
    /// per-line layers (GitHub issue 297).
    pub view: Option<gp_theme_records::place::View>,
    pub layers: Vec<gp_theme_records::line_layer::LineLayer>,
}

pub(crate) fn load(src: &Path) -> Result<Loaded> {
    let settings = theme::read(src).map_err(anyhow::Error::msg)?;
    let (mut actors, bad) = actor::read_all(src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    // The picture records the poses name, for their made-from facts
    // (GitHub issue 305).
    actor::fill_pictures(&mut actors, src);
    let mut resolved = actors.clone();
    actor::resolve(&mut resolved, src);
    let (mut rooms, bad) = room::read_all(src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    // And the pieces name, for theirs (GitHub issue 306).
    room::fill_pictures(&mut rooms, src);
    let (behaviours, bad) = behaviour::read_all(src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    let data = if settings.build.data.is_empty() {
        None
    } else {
        let game = src
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| anyhow!("{}: not in a game's themes folder", src.display()))?;
        let mut d =
            gp_theme_records::data::read(game, &settings.build.data).map_err(anyhow::Error::msg)?;
        // A pose that names its picture in the model gets its number
        // here (GitHub issue 390).
        crate::theme_data::fill_for_game(&mut d, game)?;
        Some(d)
    };
    let view = if settings.build.view.is_empty() {
        None
    } else {
        Some(gp_theme_records::place::read(src, &settings.build.view).map_err(anyhow::Error::msg)?)
    };
    let (layers, bad) = gp_theme_records::line_layer::read_all(src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    // A version 2 actor's names of the board's are its body's in the data
    // layer (GitHub issue 298): with them it makes the lines it made.
    let (actors, resolved) = match &data {
        Some(d) => {
            let mut actors = actors;
            gp_theme_records::data::join(&mut actors, d);
            let mut resolved = actors.clone();
            actor::resolve(&mut resolved, src);
            (actors, resolved)
        }
        None => (actors, resolved),
    };
    Ok(Loaded {
        settings,
        actors,
        resolved,
        rooms,
        behaviours,
        data,
        view,
        layers,
    })
}

impl Loaded {
    /// A stream made from the records; None when the plan doesn't build
    /// it.
    pub(crate) fn built(&self, s: Stream) -> Result<Option<String>> {
        build::assemble(
            s,
            &Records {
                plan: &self.settings.build,
                actors: &self.actors,
                rooms: &self.rooms,
                behaviours: &self.behaviours,
                data: self.data.as_ref(),
                view: self.view.as_ref(),
                layers: &self.layers,
            },
        )
        .map_err(|p| {
            anyhow!(
                "{} can't be made from the records: {}",
                s.file(),
                p.join("; ")
            )
        })
    }
}

/// Refuses a plane whose record has another size than its picture in the
/// theme folder `dir`: the view makes its lines by the record's (GitHub
/// issue 329). A picture not there yet is not checked.
fn plane_sizes(layers: &[gp_theme_records::line_layer::LineLayer], dir: &Path) -> Result<()> {
    for l in layers {
        let (Some(p), at) = (&l.plane, dir.join(&l.art)) else {
            continue;
        };
        if !at.exists() {
            continue;
        }
        let (w, h) = gp_theme::pix::Rgba::size_of(&at).map_err(anyhow::Error::msg)?;
        if [i64::from(w), i64::from(h)] != p.size {
            bail!(
                "line layer {}: its plane's `size` is {:?}, and {} is {w} by {h}",
                l.name,
                p.size,
                l.art
            );
        }
    }
    Ok(())
}

fn side_stream(file: &str) -> Option<Stream> {
    Stream::ALL
        .into_iter()
        .find(|s| s.is_side() && s.file() == file)
}

/// The text of side file `file` (made-from.txt, frame-checks.txt) of the
/// theme folder `dir`: the file where it is there, else the lines the
/// theme's records hold of it. NotFound when neither has it.
pub fn side_text(dir: impl AsRef<Path>, file: &str) -> io::Result<String> {
    let dir = dir.as_ref();
    match fs::read_to_string(dir.join(file)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        r => return r,
    }
    let gone = || {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} is not there, and no record of the theme holds its lines",
                dir.join(file).display()
            ),
        )
    };
    let (Some(s), Some(f)) = (side_stream(file), folders_of(dir)) else {
        return Err(gone());
    };
    let l = load(&f.src).map_err(|e| io::Error::other(e.to_string()))?;
    l.built(s)
        .map_err(|e| io::Error::other(e.to_string()))?
        .ok_or_else(gone)
}

/// Writes into the copy's theme folder `to` each side file the theme
/// folder `from` has only on its records, so the copy's tools read and
/// write it as a file.
pub(crate) fn put_side_files(from: &Path, to: &Path) -> Result<()> {
    if folders_of(from).is_none() {
        return Ok(());
    }
    for s in Stream::ALL.into_iter().filter(|s| s.is_side()) {
        if from.join(s.file()).exists() || to.join(s.file()).exists() {
            continue;
        }
        if let Ok(t) = side_text(from, s.file()) {
            fs::write(to.join(s.file()), t)
                .with_context(|| format!("writing {}", to.join(s.file()).display()))?;
        }
    }
    Ok(())
}

/// What a take puts where.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// Each stream cut, with its lines and chunks.
    pub streams: Vec<(Stream, usize, usize)>,
    /// The actors that hold lines, and the rooms.
    pub actors: usize,
    pub rooms: Vec<String>,
    /// The theme's own art.txt lines that are rules: the exceptions.
    pub exceptions: Vec<String>,
    /// Record files written and side files taken away.
    pub written: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
}

/// The first line where `made` differs from `have`, in words.
fn first_difference(file: &str, made: &str, have: &str) -> Option<String> {
    if made == have {
        return None;
    }
    let (m, h): (Vec<&str>, Vec<&str>) = (made.split('\n').collect(), have.split('\n').collect());
    let at = m
        .iter()
        .zip(&h)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| m.len().min(h.len()));
    Some(format!(
        "{file}: line {} is {:?}, the records make {:?}",
        at + 1,
        h.get(at).copied().unwrap_or("(the end)"),
        m.get(at).copied().unwrap_or("(the end)")
    ))
}

/// The lines of stream `s` the poses of the version 2 actor `a` make.
fn pose_lines(l: &Loaded, s: Stream, a: &Actor) -> Vec<String> {
    use gp_theme_records::data;
    let Some(d) = &l.data else {
        return Vec::new();
    };
    let one = std::slice::from_ref(a);
    match s {
        Stream::Art => data::pic_lines(one, d),
        Stream::MadeFrom => data::made_from_lines(one, d),
        Stream::FrameChecks => data::frame_check_lines(one, d),
    }
    .0
}

/// Reads a built file's text into its records (build::cut), the lines a
/// version 2 actor's poses make left where they are as the plan's `poses
/// NAME` entry: no record holds them, the build makes them again (GitHub
/// issue 409). The text between them is cut a part at a time.
fn cut_stream(
    l: &Loaded,
    s: Stream,
    text: &str,
    rooms: &BTreeSet<String>,
    named: &std::collections::BTreeMap<String, String>,
) -> Result<build::Cut, String> {
    let cut = |t: &str| build::cut(s, t, &l.resolved, &l.behaviours, rooms.clone(), named);
    let lines: Vec<&str> = text
        .strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect();
    // Each actor's lines, where they stand in the file.
    let mut blocks: Vec<(usize, usize, &str)> = Vec::new();
    for a in l.actors.iter().filter(|a| a.has_pose_lines()) {
        let made = pose_lines(l, s, a);
        if made.is_empty() {
            continue;
        }
        let at = (0..(lines.len() + 1).saturating_sub(made.len())).find(|&i| {
            lines[i..i + made.len()]
                .iter()
                .zip(&made)
                .all(|(h, m)| h == m)
                && !blocks
                    .iter()
                    .any(|&(b, n, _)| i < b + n && b < i + made.len())
        });
        match at {
            Some(i) => blocks.push((i, made.len(), &a.name)),
            None => {
                return Err(format!(
                    "actor {}: the {} lines its poses make are not together in {} (the first is {:?})",
                    a.name,
                    made.len(),
                    s.file(),
                    made[0]
                ));
            }
        }
    }
    if blocks.is_empty() {
        return cut(text);
    }
    blocks.sort_unstable();
    let mut out = build::Cut::default();
    let part = |from: usize, to: usize, out: &mut build::Cut| -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        // A side file's first line is its format's, the theme's: a later
        // part is read under it, and it is taken off again.
        let head = (s.is_side() && from > 0).then(|| lines[0]);
        let mut t = lines[from..to].join("\n");
        if let Some(h) = head {
            t = format!("{h}\n{t}");
        }
        let mut c = cut(&t)?;
        if let (Some(h), Some(own)) = (head, c.held.get_mut("theme")) {
            let rest = own[0].lines.strip_prefix(h).unwrap_or(&own[0].lines);
            let rest = rest.strip_prefix('\n').unwrap_or(rest).to_owned();
            if rest.is_empty() {
                own.remove(0);
                c.order.remove(0);
            } else {
                own[0].lines = rest;
            }
        }
        out.order.extend(c.order);
        for (k, v) in c.held {
            out.held.entry(k).or_default().extend(v);
        }
        for (k, v) in c.named {
            out.named.entry(k).or_insert(v);
        }
        Ok(())
    };
    let mut at = 0;
    for (i, n, name) in blocks {
        part(at, i, &mut out)?;
        out.order.push(format!("poses {name}"));
        at = i + n;
    }
    part(at, lines.len(), &mut out)?;
    Ok(out)
}

/// Cuts the theme's built files in `f` onto its records; with `write`,
/// writes them and takes the side files away. Refused, writing nothing,
/// when the records cut would not make the same bytes.
pub(crate) fn take(f: &Folders, write: bool) -> Result<Taken> {
    let l = load(&f.src)?;
    let mut have: BTreeSet<String> = l.rooms.iter().map(|r| r.name.clone()).collect();
    let mut texts: Vec<(Stream, String)> = Vec::new();
    let art_path = f.dir.join(Stream::Art.file());
    let art =
        fs::read_to_string(&art_path).with_context(|| format!("reading {}", art_path.display()))?;
    let art_cut = cut_stream(&l, Stream::Art, &art, &have, &Default::default())
        .map_err(|e| anyhow!("{}: {e}", art_path.display()))?;
    have.extend(build::new_rooms(&art_cut, &have));
    let named = art_cut.named.clone();
    let mut cuts = vec![(Stream::Art, art_cut)];
    texts.push((Stream::Art, art));
    for s in Stream::ALL.into_iter().filter(|s| s.is_side()) {
        let text = match side_text(&f.dir, s.file()) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => bail!("{e}"),
        };
        let c =
            cut_stream(&l, s, &text, &have, &named).map_err(|e| anyhow!("{}: {e}", s.file()))?;
        cuts.push((s, c));
        texts.push((s, text));
    }
    let mut settings = l.settings.clone();
    let mut actors = l.actors.clone();
    let mut rooms = l.rooms.clone();
    build::apply(&cuts, &mut settings.build, &mut actors, &mut rooms);
    let mut taken = Taken::default();
    let after = Loaded {
        settings,
        actors,
        resolved: Vec::new(),
        rooms,
        behaviours: l.behaviours.clone(),
        data: l.data.clone(),
        view: l.view.clone(),
        layers: l.layers.clone(),
    };
    for ((s, text), (_, c)) in texts.iter().zip(&cuts) {
        let made = after.built(*s)?.unwrap_or_default();
        if let Some(d) = first_difference(s.file(), &made, text) {
            bail!("the records cut from it don't make it again, so nothing is written: {d}");
        }
        taken
            .streams
            .push((*s, text.lines().count(), c.order.len()));
    }
    taken.actors = after
        .actors
        .iter()
        .filter(|a| !(a.art.is_empty() && a.made_from.is_empty() && a.frame_checks.is_empty()))
        .count();
    taken.rooms = after.rooms.iter().map(|r| r.name.clone()).collect();
    taken.exceptions = after
        .settings
        .build
        .exceptions()
        .into_iter()
        .map(str::to_owned)
        .collect();
    if !write {
        return Ok(taken);
    }
    if after.settings != l.settings {
        theme::write(&f.src, &after.settings).map_err(anyhow::Error::msg)?;
        taken.written.push(theme::path(&f.src));
    }
    for a in &after.actors {
        if l.actors.iter().any(|b| b == a) {
            continue;
        }
        taken
            .written
            .push(actor::write(&f.src, a).map_err(anyhow::Error::msg)?);
    }
    for r in &after.rooms {
        if l.rooms.iter().any(|b| b == r) {
            continue;
        }
        let empty = r.art.is_empty()
            && r.made_from.is_empty()
            && r.frame_checks.is_empty()
            && r.planes.is_empty();
        if empty {
            let p = room::path(&f.src, &r.name);
            if p.is_file() {
                fs::remove_file(&p).with_context(|| format!("removing {}", p.display()))?;
                taken.removed.push(p);
            }
            continue;
        }
        taken
            .written
            .push(room::write(&f.src, r).map_err(anyhow::Error::msg)?);
    }
    for s in Stream::ALL.into_iter().filter(|s| s.is_side()) {
        let p = f.dir.join(s.file());
        if p.is_file() {
            fs::remove_file(&p).with_context(|| format!("removing {}", p.display()))?;
            taken.removed.push(p);
        }
    }
    Ok(taken)
}

/// Takes what a tool wrote into the theme `root` (GAME/themes/THEME, a
/// worktree's) onto its records, when the theme is built from them; a
/// theme with no build plan is left as it is.
pub fn take_written(root: &Path) -> Result<()> {
    let Some(f) = folders_of(&root.join("theme")) else {
        return Ok(());
    };
    if theme::read(&f.src)
        .map_err(anyhow::Error::msg)?
        .build
        .is_empty()
    {
        return Ok(());
    }
    take(&f, true).map(|_| ())
}

/// The sounds the theme folder `dir` has for the game's roles, as look.txt
/// lists them (GitHub issue 378): each role's file, then the further takes
/// in turn. A file no page plays is not listed.
fn sound_files(dir: &Path) -> Vec<String> {
    use gp_present::looks::{ROLES_DIR, TAKES_DIR, role_take, take_file};
    let mut takes: Vec<(bool, String, u32)> = Vec::new();
    for folder in [ROLES_DIR, TAKES_DIR] {
        for f in fs::read_dir(dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = format!("{folder}{}", f.file_name().to_string_lossy());
            if let Some((role, take)) = role_take(&file) {
                takes.push((take > 1, role.to_owned(), take));
            }
        }
    }
    takes.sort();
    takes.iter().map(|(_, r, n)| take_file(r, *n)).collect()
}

/// The look.txt made for the theme: its id, the package's title, art.txt
/// and its sound files.
fn built_look(f: &Folders, id: &str) -> String {
    let title = fs::read_to_string(f.root.join("package.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("package")?.get("title")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| id.to_owned());
    gp_present::looks::Look {
        id: id.to_owned(),
        title,
        art: Some(Stream::Art.file().to_owned()),
        files: sound_files(&f.dir),
        ..gp_present::looks::Look::default()
    }
    .write()
}

/// The files art.txt draws that the theme folder doesn't have.
fn missing_files(dir: &Path, art: &str) -> Vec<String> {
    gp_present::art::ArtRules::read(art)
        .map(|r| r.files())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !dir.join(p).is_file())
        .collect()
}

/// A picture art.txt draws with no transform that isn't made at its box
/// times the look's scale (GitHub issue 404).
struct OffSize {
    file: String,
    is: [u32; 2],
    /// The sizes it is drawn at, in the look's pixels: one, or one for
    /// each box where the rules draw it in several.
    drawn: Vec<[u32; 2]>,
    /// The percent of its box times the scale it is made at (`#+
    /// made_at`, [`made_at`]): 100 but for a sequence's picture a line
    /// says is made smaller.
    made: u32,
}

impl OffSize {
    /// The one size it must be made at; None when it is drawn at several.
    fn want(&self) -> Option<[u32; 2]> {
        match self.drawn[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    fn said(&self) -> String {
        let sizes: Vec<String> = self
            .drawn
            .iter()
            .map(|d| format!("{} by {}", d[0], d[1]))
            .collect();
        format!(
            "  {} is {} by {}, {} {}{}",
            self.file,
            self.is[0],
            self.is[1],
            if self.made < 100 {
                format!("made at {}% of its box times the scale,", self.made)
            } else {
                "drawn".to_owned()
            },
            sizes.join(" and "),
            match self.want() {
                Some(_) => "",
                None => ": no one size is right, so each needs a picture of its own",
            }
        )
    }

    /// Whether making it `to` makes it smaller with nothing made larger:
    /// then it is the mean of the pixels it covers ([`made_at::shrunk`]).
    fn shrinks(&self, to: [u32; 2]) -> bool {
        self.made < 100 && to[0] <= self.is[0] && to[1] <= self.is[1]
    }

    /// The picture made its size by the nearest pixel, as
    /// `gp_look::paint` samples a draw with no transform. One a `#+
    /// made_at` line makes smaller is the mean of the pixels it covers,
    /// kept in its own format (a WebP at `quality`).
    fn resized(&self, dir: &Path, to: [u32; 2], quality: u8) -> Result<()> {
        let at = dir.join(&self.file);
        let p = gp_theme::pix::Rgba::load(&at).map_err(anyhow::Error::msg)?;
        if self.shrinks(to) {
            let before = fs::read(&at).with_context(|| at.display().to_string())?;
            let bytes = made_at::kept_as(&before, &made_at::shrunk(&p, to), quality)
                .map_err(anyhow::Error::msg)?;
            return fs::write(&at, bytes).with_context(|| format!("writing {}", at.display()));
        }
        let mut out = gp_theme::pix::Rgba::new(to[0], to[1]);
        let from = |v: u32, of: u32, to: u32| (u64::from(v) * u64::from(of) / u64::from(to)) as u32;
        for y in 0..to[1] {
            for x in 0..to[0] {
                let c = p.get(from(x, p.width, to[0]), from(y, p.height, to[1]));
                out.set(x, y, c);
            }
        }
        fs::write(&at, out.png()).with_context(|| format!("writing {}", at.display()))
    }
}

/// The pictures art.txt draws with no transform that aren't their box
/// times its scale, in the order it names them. A file that is missing or
/// no PNG is not measured.
fn off_size(dir: &Path, art: &str) -> Vec<OffSize> {
    let Ok(rules) = gp_present::art::ArtRules::read(art) else {
        return Vec::new();
    };
    let k = i64::from(rules.scale.max(1));
    let smaller = rules.made_at();
    let mut out: Vec<OffSize> = Vec::new();
    for (file, size) in rules.boxes() {
        let drawn = [size[0] * k, size[1] * k].map(|v| u32::try_from(v).unwrap_or(0));
        if drawn.contains(&0) {
            continue;
        }
        let made = (smaller.iter().find(|(f, _)| *f == file)).map_or(100, |(_, p)| *p);
        let drawn = drawn.map(|v| made_at::part(v, made));
        if let Some(o) = out.iter_mut().find(|o| o.file == file) {
            o.drawn.push(drawn);
            continue;
        }
        if let Ok((w, h)) = gp_theme::pix::Rgba::size_of(&dir.join(&file)) {
            out.push(OffSize {
                file,
                is: [w, h],
                drawn: vec![drawn],
                made,
            });
        }
    }
    out.retain(|o| o.drawn.iter().any(|d| *d != o.is));
    out
}

fn places(a: &BuildArgs) -> Result<Folders> {
    let games = gp_cli_kit::games::games_of(a.games.as_deref(), &a.game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(a.games.as_deref())
        )
    })?;
    let dir = games
        .join(&a.game)
        .join("themes")
        .join(&a.theme)
        .join("theme");
    if !dir.is_dir() {
        bail!("{} is not there", dir.display());
    }
    folders_of(&dir).ok_or_else(|| {
        anyhow!(
            "{} has no source folder {}-src beside it",
            dir.display(),
            a.theme
        )
    })
}

pub fn run(a: &BuildArgs, _paths: &gp_evidence::Paths) -> Result<Outcome> {
    let f = places(a)?;
    let at = format!("{}/{}", a.game, a.theme);
    if a.take {
        let t = take(&f, a.write)?;
        let mut text = format!(
            "{at}: {} onto the records",
            if a.write {
                "taken"
            } else {
                "would be taken (give --write)"
            }
        );
        for (s, lines, chunks) in &t.streams {
            let _ = write!(text, "\n  {}: {lines} lines in {chunks} places", s.file());
        }
        let _ = write!(
            text,
            "\n  {} actors hold lines, {} rooms: {}\n  {} lines of art.txt no record makes yet (the theme's own, in its settings' [build]):",
            t.actors,
            t.rooms.len(),
            t.rooms.join(" "),
            t.exceptions.len()
        );
        for e in &t.exceptions {
            let _ = write!(text, "\n    {e}");
        }
        for p in &t.written {
            let _ = write!(text, "\n  wrote {}", p.display());
        }
        for p in &t.removed {
            let _ = write!(text, "\n  took away {}", p.display());
        }
        return Ok(Outcome::ok(
            json!({
                "theme": at,
                "written": a.write,
                "streams": t.streams.iter().map(|(s, l, c)| json!({"file": s.file(), "lines": l, "places": c})).collect::<Vec<_>>(),
                "actors": t.actors,
                "rooms": t.rooms,
                "exceptions": t.exceptions,
                "wrote": t.written,
                "removed": t.removed,
            }),
            text,
        ));
    }
    if let Some(format) = &a.convert {
        return convert::run(a, &f, format);
    }
    if a.pack {
        return pack::run(a, &f);
    }
    let l = load(&f.src)?;
    plane_sizes(&l.layers, &f.dir)?;
    let Some(art) = l.built(Stream::Art)? else {
        return Ok(Outcome::ok(
            json!({"theme": at, "plan": false}),
            format!(
                "{at} has no build plan: nothing builds it yet (gp theme build {} {} --take cuts its art.txt onto its records)",
                a.game, a.theme
            ),
        ));
    };
    let look = built_look(&f, &a.theme);
    let mut problems = Vec::new();
    let mut changes = Vec::new();
    for (file, made) in [
        (Stream::Art.file(), &art),
        (gp_present::looks::LOOK_FILE, &look),
    ] {
        let have = fs::read_to_string(f.dir.join(file)).unwrap_or_default();
        if let Some(d) = first_difference(file, made, &have) {
            changes.push(file.to_owned());
            problems.push(d);
        }
    }
    for s in Stream::ALL.into_iter().filter(|s| s.is_side()) {
        if f.dir.join(s.file()).is_file() {
            problems.push(format!(
                "{} is there: its facts are the records' (gp theme build {} {} --take --write takes it onto them)",
                s.file(),
                a.game,
                a.theme
            ));
        }
    }
    for m in missing_files(&f.dir, &art) {
        problems.push(format!("art.txt draws {m}, which the theme does not have"));
    }
    problems.extend(pack::problems(&f.dir, &art, a));
    let wrote = a.write && !a.check;
    let mut off = off_size(&f.dir, &art);
    let mut resized = Vec::new();
    // What a picture made smaller is written at when it is a WebP.
    let quality = gp_mcp::layers::theme_of(&gp_mcp::pose::source_run(&f.src)).picture_quality();
    if a.resize {
        for (o, to) in off.iter().filter_map(|o| Some((o, o.want()?))) {
            if wrote {
                o.resized(&f.dir, to, quality)?;
            }
            resized.push(format!(
                "{} {} {} by {} by {} (it {} {} by {}{})",
                if wrote { "made" } else { "would make" },
                o.file,
                to[0],
                to[1],
                if o.shrinks(to) {
                    "the mean of the pixels it covers"
                } else {
                    "the nearest pixel"
                },
                if wrote { "was" } else { "is" },
                o.is[0],
                o.is[1],
                if wrote { "" } else { "; give --write" }
            ));
        }
        off.retain(|o| o.want().is_none());
    }
    if !off.is_empty() {
        problems.push(format!(
            "{} art.txt draws with no transform {} not made at the box times the scale{}:",
            if off.len() == 1 {
                "1 picture".to_owned()
            } else {
                format!("{} pictures", off.len())
            },
            if off.len() == 1 { "is" } else { "are" },
            if off.iter().any(|o| o.want().is_some()) {
                format!(
                    " (gp theme build {} {} --resize --write makes each its size by the nearest pixel)",
                    a.game, a.theme
                )
            } else {
                String::new()
            }
        ));
        problems.extend(off.iter().map(OffSize::said));
    }
    if wrote {
        for file in &changes {
            let made = if file == Stream::Art.file() {
                &art
            } else {
                &look
            };
            fs::write(f.dir.join(file), made)
                .with_context(|| format!("writing {}", f.dir.join(file).display()))?;
        }
    }
    let exceptions = l.settings.build.exceptions().len();
    let mut text = if a.check {
        if problems.is_empty() {
            format!(
                "{at}: art.txt and look.txt are what the records make ({exceptions} lines of art.txt are the theme's own)"
            )
        } else {
            format!("{at}: the built files are not what the records make")
        }
    } else if changes.is_empty() {
        format!("{at}: art.txt and look.txt are what the records make; nothing to write")
    } else if wrote {
        format!("{at}: wrote {}", changes.join(" and "))
    } else {
        format!("{at}: would write {} (give --write)", changes.join(" and "))
    };
    for p in problems.iter().chain(&resized) {
        let _ = write!(text, "\n  {p}");
    }
    let failed = a.check && !problems.is_empty();
    Ok(Outcome {
        json: json!({"theme": at, "plan": true, "changes": changes, "problems": problems, "resized": resized, "written": wrote, "exceptions": exceptions}),
        text,
        exit: u8::from(failed),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Moss Hop theme with an actor and its source folder, art.txt and
    /// made-from.txt as a fit leaves them.
    fn theme(d: &Path) -> Folders {
        let root = d.join("mosshop").join("themes").join("dusk");
        let dir = root.join("theme");
        let src = d.join("mosshop").join("themes").join("dusk-src");
        fs::create_dir_all(dir.join("art")).unwrap();
        fs::create_dir_all(&src).unwrap();
        fs::write(d.join("mosshop").join("roms.toml"), "").unwrap();
        for file in ["art/hop.png", "art/a.png"] {
            fs::write(dir.join(file), b"png").unwrap();
        }
        fs::write(
            root.join("package.toml"),
            "[package]\nname = \"me/dusk\"\ntitle = \"Dusk\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("look.txt"),
            "gp-look 1\nid dusk\ntitle Dusk\nart art.txt\n",
        )
        .unwrap();
        fs::write(
            dir.join("art.txt"),
            "gp-art 1\nscale 4\n# the frog\npic sprite-frog-01 art/hop.png 32 32 0 0\npic letter-A art/a.png 16 16 0 0\n#+ room screen_pond\n#+ room_cells t01 tile=0x01\n",
        )
        .unwrap();
        fs::write(
            dir.join("made-from.txt"),
            "gp-made-from 1\nsheets sheets.json\ncell sheet-01 F01 sprite-frog-01\n",
        )
        .unwrap();
        actor::write(
            &src,
            &Actor {
                name: "frog".into(),
                sprites: vec!["sprite-frog-01".into()],
                ..Actor::default()
            },
        )
        .unwrap();
        folders_of(&dir).unwrap()
    }

    /// GitHub issue 379: a theme's pictures written as lossy WebP are
    /// named so in art.txt and the records, pass the check (their size
    /// rule too) and are what the tools' painter paints. One made so is
    /// never made again from itself.
    #[test]
    fn a_theme_converted_to_webp_checks_and_paints_and_is_not_converted_twice() {
        use gp_present::art::{ART_SUB, Art, ArtDraw, ArtRules, Of, Src};
        use gp_theme::pix::Rgba;
        if Rgba::new(1, 1).webp(80).is_err() {
            eprintln!("skipped: cwebp, which writes a WebP, is not installed");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let f = theme(d.path());
        // A figure with a soft edge and a grain, at its box times the scale.
        let mut hop = Rgba::new(128, 128);
        for (i, p) in hop.pixels.iter_mut().enumerate() {
            let (x, y) = ((i % 128) as i32 - 64, (i / 128) as i32 - 64);
            let grain = (i as u32).wrapping_mul(2_654_435_761) >> 27;
            let a = (60 * 60 - x * x - y * y).clamp(0, 255) as u8;
            *p = [(150 + x) as u8, (110 + y + grain as i32) as u8, 90, a];
        }
        fs::write(f.dir.join("art/hop.png"), hop.png()).unwrap();
        fs::write(f.dir.join("art/a.png"), Rgba::new(64, 64).png()).unwrap();
        let games = d.path().to_path_buf();
        let args = |check: bool, take: bool, convert: bool| BuildArgs {
            game: "mosshop".into(),
            theme: "dusk".into(),
            games: Some(games.clone()),
            check,
            take,
            write: !check,
            resize: false,
            convert: convert.then(|| "webp".to_owned()),
            pack: false,
            quality: None,
        };
        let paths = gp_evidence::Paths::resolve(Some(d.path().join("home")), None, None).unwrap();
        run(&args(false, true, false), &paths).unwrap();
        let made = run(&args(false, false, true), &paths).unwrap();
        assert!(made.text.contains("art/hop.png"), "{}", made.text);
        assert!(!f.dir.join("art/hop.png").exists());
        let bytes = fs::read(f.dir.join("art/hop.webp")).unwrap();
        assert!(Rgba::is_lossy(&bytes) && bytes.len() < hop.png().len());
        let ok = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(ok.exit, 0, "{}", ok.text);
        // The tools' painter paints the file, near the picture it was made
        // from.
        let art = fs::read_to_string(f.dir.join("art.txt")).unwrap();
        let rules = ArtRules::read(&art).unwrap();
        let n = rules.files().iter().position(|x| x == "art/hop.webp");
        let present = gp_present::Present {
            pictures: vec![gp_present::Picture {
                file: "sprite-frog-01".into(),
                size: [32, 32],
            }],
            ..Default::default()
        };
        let art = Art::new(rules, &present).unwrap();
        let draw = ArtDraw {
            src: Src::Art(n.unwrap() as u32),
            x: 0,
            y: 0,
            w: 32 * ART_SUB,
            h: 32 * ART_SUB,
            flip_x: false,
            flip_y: false,
            alpha: 255,
            cut: Vec::new(),
            clip: None,
            transform: None,
            white: 0,
            lines: Vec::new(),
            slants: Vec::new(),
            of: Of::Other,
            by: None,
        };
        let mut img = Rgba::new(128, 128);
        img.pixels.fill([90, 90, 90, 255]);
        let mut pics = gp_look::paint::Pictures::new(&f.dir);
        gp_look::paint::draws(&mut img, [0, 0], 4, &[draw], &art, None, &mut pics);
        let over = |h: &[u8; 4], k: usize| {
            let a = u32::from(h[3]);
            (u32::from(h[k]) * a + 90 * (255 - a)) / 255
        };
        let apart: u32 = img
            .pixels
            .iter()
            .zip(&hop.pixels)
            .map(|(p, h)| {
                (0..3)
                    .map(|k| u32::from(p[k]).abs_diff(over(h, k)))
                    .max()
                    .unwrap()
            })
            .sum();
        assert!(img.pixels.iter().any(|p| p[0] != 90), "nothing painted");
        assert!(apart / (128 * 128) < 8, "{apart}");
        // Again, to any format: refused, for the source is lossy now.
        let e = run(&args(false, false, true), &paths)
            .err()
            .map(|e| e.to_string());
        assert!(
            e.as_ref()
                .is_some_and(|e| e.contains("already a lossy WebP")),
            "{e:?}"
        );
    }

    #[test]
    fn a_take_puts_the_lines_on_the_records_and_the_side_facts_read_the_same_after() {
        let d = tempfile::tempdir().unwrap();
        let f = theme(d.path());
        let made = fs::read_to_string(f.dir.join("made-from.txt")).unwrap();
        // A dry run writes nothing.
        let t = take(&f, false).unwrap();
        assert!(t.written.is_empty() && f.dir.join("made-from.txt").is_file());
        assert_eq!(t.exceptions, vec!["gp-art 1", "scale 4"]);
        assert_eq!(t.rooms, vec!["screen_pond", "text"]);
        take(&f, true).unwrap();
        assert!(!f.dir.join("made-from.txt").exists());
        assert!(room::path(&f.src, "text").is_file());
        let frog =
            actor::from_text(&fs::read_to_string(actor::path(&f.src, "frog")).unwrap()).unwrap();
        assert_eq!(frog.made_from[0].lines, "cell sheet-01 F01 sprite-frog-01");
        assert_eq!(side_text(&f.dir, "made-from.txt").unwrap(), made);
        assert_eq!(
            side_text(&f.dir, "frame-checks.txt").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        // A copy of the theme gets the file back.
        let copy = d.path().join("copy").join("theme");
        fs::create_dir_all(&copy).unwrap();
        put_side_files(&f.dir, &copy).unwrap();
        assert_eq!(
            fs::read_to_string(copy.join("made-from.txt")).unwrap(),
            made
        );
    }

    #[test]
    fn the_check_holds_art_txt_to_the_records_and_fails_on_a_hand_edit() {
        let d = tempfile::tempdir().unwrap();
        let f = theme(d.path());
        let games = d.path().to_path_buf();
        let args = |check: bool, take: bool, write: bool| BuildArgs {
            game: "mosshop".into(),
            theme: "dusk".into(),
            games: Some(games.clone()),
            check,
            take,
            write,
            resize: false,
            convert: None,
            pack: false,
            quality: None,
        };
        let paths = gp_evidence::Paths::resolve(Some(d.path().join("home")), None, None).unwrap();
        // No plan yet: the check passes, nothing builds the theme.
        assert_eq!(run(&args(true, false, false), &paths).unwrap().exit, 0);
        run(&args(false, true, true), &paths).unwrap();
        let ok = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(ok.exit, 0, "{}", ok.text);
        let art = fs::read_to_string(f.dir.join("art.txt")).unwrap();
        fs::write(f.dir.join("art.txt"), art.replace("32 32 0 0", "32 32 2 0")).unwrap();
        let bad = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(bad.exit, 1);
        assert!(bad.text.contains("art.txt: line 4"), "{}", bad.text);
        // A build writes it back as the records make it.
        run(&args(false, false, true), &paths).unwrap();
        assert_eq!(fs::read_to_string(f.dir.join("art.txt")).unwrap(), art);
        // A side file written again by a tool fails the check until taken.
        fs::write(
            f.dir.join("frame-checks.txt"),
            "gp-frame-checks 1\nsprite-frog-01 F01 abc ok\n",
        )
        .unwrap();
        assert_eq!(run(&args(true, false, false), &paths).unwrap().exit, 1);
        take_written(&f.root).unwrap();
        assert_eq!(run(&args(true, false, false), &paths).unwrap().exit, 0);
        assert_eq!(
            side_text(&f.dir, "frame-checks.txt").unwrap(),
            "gp-frame-checks 1\nsprite-frog-01 F01 abc ok\n"
        );
        // GitHub issue 404: a picture drawn with no transform is its box
        // times the scale. One that is not fails the check by name, and
        // --resize makes it so by the nearest pixel, only with --write.
        let hop = f.dir.join("art/hop.png");
        let mut small = gp_theme::pix::Rgba::new(2, 2);
        small.set(1, 0, [200, 0, 0, 255]);
        fs::write(&hop, small.png()).unwrap();
        let bad = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(bad.exit, 1);
        let said = "art/hop.png is 2 by 2, drawn 128 by 128";
        assert!(bad.text.contains(said), "{}", bad.text);
        assert!(bad.text.contains("--resize --write"), "{}", bad.text);
        let resize = |write: bool| BuildArgs {
            resize: true,
            convert: None,
            pack: false,
            quality: None,
            ..args(false, false, write)
        };
        let dry = run(&resize(false), &paths).unwrap();
        assert!(dry.text.contains("would make art/hop.png 128 by 128"));
        assert_eq!(fs::read(&hop).unwrap(), small.png());
        run(&resize(true), &paths).unwrap();
        let made = gp_theme::pix::Rgba::load(&hop).unwrap();
        assert_eq!((made.width, made.height), (128, 128));
        assert_eq!(made.get(63, 127), [0, 0, 0, 0]);
        assert_eq!(made.get(64, 0), [200, 0, 0, 255]);
        assert_eq!(run(&args(true, false, false), &paths).unwrap().exit, 0);
        // A sequence's picture a `#+ made_at` line says is made at half
        // its box times the scale (GitHub issue 448) is held to that size,
        // and made so as the mean of the pixels each new one covers.
        let rules = "gp-art 1\nscale 4\n#+ play frog hop 0 4 art/far.png 32 32 0 0\n#+ made_at 50 frog hop\n";
        let mut far = gp_theme::pix::Rgba::new(128, 128);
        far.set(0, 0, [200, 0, 0, 255]);
        far.set(1, 0, [100, 0, 0, 255]);
        fs::write(f.dir.join("art/far.png"), far.png()).unwrap();
        let off = off_size(&f.dir, rules);
        assert_eq!(off.len(), 1);
        assert_eq!((off[0].want(), off[0].made), (Some([64, 64]), 50));
        assert!(off[0].said().contains("made at 50%"), "{}", off[0].said());
        off[0].resized(&f.dir, [64, 64], 80).unwrap();
        let half = gp_theme::pix::Rgba::load(&f.dir.join("art/far.png")).unwrap();
        assert_eq!((half.width, half.height), (64, 64));
        assert_eq!(half.get(0, 0), [150, 0, 0, 128]);
        assert!(off_size(&f.dir, rules).is_empty());
        // A sequence's pictures as one pack, which a page reads with one
        // request: the files as they are behind a list of their names,
        // named in art.txt, and held to its pictures after.
        let two = "gp-art 1\nscale 4\n#+ play frog hop 0 4 art/far.png 32 32 0 0\n#+ play frog hop 4 8 art/a.png 32 32 0 0\n";
        fs::write(f.dir.join("art.txt"), two).unwrap();
        let pack = |write: bool| BuildArgs {
            pack: true,
            ..args(false, false, write)
        };
        let at = f.dir.join("art/packs/frog.hop.pack");
        let dry = run(&pack(false), &paths).unwrap();
        assert!(
            dry.text.contains("would write 1 pack of 2 pictures"),
            "{}",
            dry.text
        );
        assert!(!at.exists());
        run(&pack(true), &paths).unwrap();
        let named = fs::read_to_string(f.dir.join("art.txt")).unwrap();
        assert_eq!(
            named,
            format!("{two}#+ pack frog hop art/packs/frog.hop.pack\n")
        );
        let far = fs::read(f.dir.join("art/far.png")).unwrap();
        let mut want = b"gp-pack 1\n\x02\0\0\0\x0b\0art/far.png".to_vec();
        want.extend((far.len() as u32).to_le_bytes());
        want.extend(b"\x09\0art/a.png\x03\0\0\0");
        want.extend(&far);
        want.extend(b"png");
        assert_eq!(fs::read(&at).unwrap(), want);
        assert!(pack::problems(&f.dir, &named, &pack(false)).is_empty());
        fs::write(f.dir.join("art/a.png"), b"other").unwrap();
        let stale = pack::problems(&f.dir, &named, &pack(false));
        assert_eq!(stale.len(), 1);
        assert!(
            stale[0].contains("is not the pictures of frog hop"),
            "{}",
            stale[0]
        );
    }

    /// GitHub issue 378: the look's sounds, its roles' files and their
    /// further takes, are listed in the look.txt the build makes.
    #[test]
    fn a_built_look_lists_its_sound_files() {
        let d = tempfile::tempdir().unwrap();
        let f = theme(d.path());
        let args = |check: bool, take: bool, write: bool| BuildArgs {
            game: "mosshop".into(),
            theme: "dusk".into(),
            games: Some(d.path().to_path_buf()),
            check,
            take,
            write,
            resize: false,
            convert: None,
            pack: false,
            quality: None,
        };
        let paths = gp_evidence::Paths::resolve(Some(d.path().join("home")), None, None).unwrap();
        run(&args(false, true, true), &paths).unwrap();
        for file in [
            "roles/x.wav",
            "roles/hop.wav",
            "takes/hop.10.wav",
            "takes/hop.2.wav",
            // No page plays these.
            "roles/hop.txt",
            "notes.txt",
        ] {
            let at = f.dir.join("sound").join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, b"wav").unwrap();
        }
        let bad = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(bad.exit, 1, "the look lists no sound yet: {}", bad.text);
        run(&args(false, false, true), &paths).unwrap();
        assert_eq!(
            fs::read_to_string(f.dir.join("look.txt")).unwrap(),
            "gp-look 1\nid dusk\ntitle Dusk\nart art.txt\nfile sound/roles/hop.wav\n\
             file sound/roles/x.wav\nfile sound/takes/hop.2.wav\nfile sound/takes/hop.10.wav\n"
        );
        let ok = run(&args(true, false, false), &paths).unwrap();
        assert_eq!(ok.exit, 0, "{}", ok.text);
    }

    /// GitHub issue 380: a line layer is on each screen the data layer
    /// gives its room, a plane and one with keys.
    #[test]
    fn a_line_layer_is_on_each_screen_of_its_room() {
        let d = tempfile::tempdir().unwrap();
        let f = theme(d.path());
        let args = |take: bool, write: bool| BuildArgs {
            game: "mosshop".into(),
            theme: "dusk".into(),
            games: Some(d.path().to_path_buf()),
            check: false,
            take,
            write,
            resize: false,
            convert: None,
            pack: false,
            quality: None,
        };
        let paths = gp_evidence::Paths::resolve(Some(d.path().join("home")), None, None).unwrap();
        run(&args(true, true), &paths).unwrap();
        let put = |at: PathBuf, text: &str| {
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        };
        let game = d.path().join("mosshop");
        put(
            game.join("data/first.toml"),
            "set = \"first\"\n[[room]]\nname = \"glade\"\nscreen = \"level-main.png\"\n\
             [[room]]\nname = \"glade\"\nscreen = \"level-title.png\"\n\
             screens = [\"level-main.png\", \"level-end.png\"]\n",
        );
        put(
            f.src.join("views/hall.toml"),
            "format = \"gp-view 2\"\nname = \"hall\"\nkind = \"perspective\"\n\
             nearer = \"less\"\nvanish = [128, 80]\nfocal = 200\nheight = 60\neye = -100\n\n\
             [[track]]\nlane = 0\nacross = 0\n",
        );
        put(
            f.src.join("line-layers/floor.toml"),
            "format = \"gp-line-layer 2\"\nname = \"floor\"\nart = \"art/floor.png\"\n\
             room = \"glade\"\n[plane]\nsize = [4, 4]\nalong = 64\nacross = 64\n",
        );
        put(
            f.src.join("line-layers/road.toml"),
            "format = \"gp-line-layer 1\"\nname = \"road\"\nart = \"art/road.png\"\n\
             room = \"glade\"\nlane = 0\n[[key]]\nrow = 120\nsrc = 0\nscale = 256\n\
             [[key]]\nrow = 124\nsrc = 64\nscale = 1024\n",
        );
        let mut settings = theme::read(&f.src).unwrap();
        settings.build.data = "first".into();
        settings.build.view = "hall".into();
        theme::write(&f.src, &settings).unwrap();
        run(&args(false, true), &paths).unwrap();
        let art = fs::read_to_string(f.dir.join("art.txt")).unwrap();
        let rules = gp_present::art::ArtRules::read(&art).unwrap();
        let passed = |l: &str| l.starts_with("#+ plane") || l.starts_with("#+ line_");
        assert!(
            !rules.skipped.iter().any(|(_, l)| passed(l)),
            "{:?}\n{art}",
            rules.skipped
        );
        let want = ["level-main.png", "level-title.png", "level-end.png"];
        let planes: Vec<&str> = rules
            .depth
            .planes
            .iter()
            .filter_map(|p| p.screen.as_deref())
            .collect();
        assert_eq!(planes, want, "{art}");
        let layers: Vec<(&str, usize)> = rules
            .depth
            .layers
            .iter()
            .filter_map(|l| Some((l.screen.as_deref()?, l.keys.len())))
            .collect();
        assert_eq!(layers, want.map(|s| (s, 2)), "{art}");
    }
}
