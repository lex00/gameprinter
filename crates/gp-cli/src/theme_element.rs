//! `gp theme element`: the records of a theme's pictures that are not a
//! pose's (docs/theme-kit.md, "Elements"; docs/formats/element.md; GitHub
//! issue 101; gp_mcp::element).
//!
//! - `check` gives every picture file the theme's art.txt draws one class:
//!   a pose's, recorded, changed, adopted, adopted and changed, or none.
//!   It writes nothing.
//! - `show` prints one element's record.
//! - `adopt` writes an adopted record for pictures that have none: the
//!   shipped file's hash and size, and why gp cannot make it again.
//!
//! The theme is `GAME/themes/NAME/theme` in the games checkout and its
//! records are in `GAME/themes/NAME-src/elements`. No step of a record is
//! run here: a recorded picture is one whose hash is the record's.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Subcommand, ValueEnum};
use gp_evidence::Paths;
use gp_mcp::element::{self, Record, Source};
use gp_present::art::{ArtRules, OnRule};
use serde::Serialize;
use serde_json::json;

use crate::Outcome;
use crate::theme_fit_large::{MADE_FROM, MadeKind, made_lines};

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

#[derive(Subcommand)]
pub enum ElementCmd {
    /// Give every picture file a theme's art.txt draws one class, by the
    /// element records in the theme's source folder
    /// (GAME/themes/THEME-src/elements): pose (fitted from a pose's cell,
    /// whose record is the pose's), recorded (a record's output names the
    /// file and its sha256 is the file's; the record's steps are not run
    /// yet, so this does not say a rebuild gives the file), changed (a
    /// record names it and the file's bytes are others), adopted (a record
    /// says gp cannot make it again, and its hash is the file's), adopted
    /// and changed, or none (no record). Prints the count of each class,
    /// then the files of each class but pose, the theme's picture files
    /// nothing draws, the records that feed a line art.txt no longer has,
    /// and what is wrong with any record. Exits 0; with --strict, 1 when a
    /// picture is none, changed, or adopted and changed. Writes nothing.
    Check {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its folder's name in GAME/themes.
        theme: String,
        /// Only the pictures of this element's record.
        #[arg(long, value_name = "ID")]
        only: Option<String>,
        /// Exit 1 when a picture has no record, or a record's hash is not
        /// its file's.
        #[arg(long)]
        strict: bool,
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
    /// which are not run yet, the files it writes with their sha256, and
    /// its approval; then anything wrong with the record. Writes nothing.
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
    /// with --id. Refused for a pose's picture, a picture a record
    /// already names, a file art.txt does not draw, and an id that has a
    /// record. Without --write it writes nothing: it lists the records it
    /// would write. With it, it writes them to
    /// GAME/themes/THEME-src/elements and changes no file that is there.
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
        /// Every picture art.txt draws that has no record and is no
        /// pose's.
        #[arg(long)]
        all_unrecorded: bool,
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
}

/// The folders a command reads: the theme's `theme/` and its source
/// folder, in the games checkout unless named.
struct Folders {
    theme: PathBuf,
    src: PathBuf,
}

fn folders(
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
const RECORDED: &str = "recorded";
const CHANGED: &str = "changed";
const ADOPTED: &str = "adopted";
const ADOPTED_CHANGED: &str = "adopted, changed";
const NONE: &str = "none";
/// The classes, in the order they are counted.
const CLASSES: [&str; 6] = [POSE, RECORDED, CHANGED, ADOPTED, ADOPTED_CHANGED, NONE];
/// The classes --strict fails on.
const STRICT: [&str; 3] = [CHANGED, ADOPTED_CHANGED, NONE];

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
}

/// A theme's pictures by class, and what else `check` says.
struct Inventory {
    entries: Vec<Entry>,
    /// Picture files in the theme folder that art.txt does not draw.
    undrawn: Vec<String>,
    /// Records that feed a line art.txt no longer has.
    stale: Vec<String>,
    /// What is wrong with the records.
    problems: Vec<String>,
    records: Vec<Record>,
    /// art.txt's lines, each as its words.
    lines: Vec<Vec<String>>,
}

/// The picture files a pose's fit drew: each a `pic` rule draws for a game
/// picture made-from.txt names under a `cell` line, and each a `#+ with`
/// rule draws for one a fit copied to another name (`placed NAME with`).
fn pose_files(rules: &ArtRules, made: &str) -> BTreeSet<String> {
    let (mut cells, mut held): (BTreeSet<String>, BTreeSet<String>) = Default::default();
    for l in made_lines(made) {
        match l.kind {
            MadeKind::Cell { .. } => cells.extend(l.names),
            MadeKind::PlacedWith(_) => held.extend(l.names),
            _ => {}
        }
    }
    let body = |n: &str| n.split_once('@').map_or(n, |(b, _)| b).to_owned();
    let named = |set: &BTreeSet<String>, n: &str| set.contains(n) || set.contains(&body(n));
    let mut out = BTreeSet::new();
    let plain = rules
        .pics
        .iter()
        .chain(rules.region_pics.iter().map(|(_, p)| p))
        .chain(rules.on_screen.iter().filter_map(|o| match &o.rule {
            OnRule::Pic(p) => Some(p),
            _ => None,
        }));
    for p in plain {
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

/// The art.txt lines a file feeds: each line that names it, by the line's
/// words before the file's name.
fn feeds_of(lines: &[Vec<String>], file: &str) -> Vec<String> {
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

fn inventory(f: &Folders) -> Result<Inventory> {
    let art = f.theme.join("art.txt");
    let text = fs::read_to_string(&art)
        .with_context(|| format!("{}: a theme's theme/ folder has art.txt", art.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art.display()))?;
    let lines: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split_whitespace().map(str::to_owned).collect())
        .collect();
    let made = fs::read_to_string(f.theme.join(MADE_FROM)).unwrap_or_default();
    let poses = pose_files(&rules, &made);
    let (records, mut problems) = element::read_all(&f.src);
    for r in &records {
        problems.extend(
            element::problems(r)
                .into_iter()
                .map(|p| format!("{}: {p}", r.id)),
        );
    }
    problems.extend(element::problems_across(&records));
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
            let class = match of {
                _ if poses.contains(file) => POSE,
                None => NONE,
                Some((r, o)) => {
                    let same = sha256.as_deref() == Some(o.sha256.as_str());
                    match (matches!(r.source, Source::Adopted(_)), same) {
                        (true, true) => ADOPTED,
                        (true, false) => ADOPTED_CHANGED,
                        (false, true) => RECORDED,
                        (false, false) => CHANGED,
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
        records,
        lines,
    })
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What `gp theme element check` says.
fn check_text(inv: &Inventory, entries: &[&Entry], only: Option<&str>) -> String {
    let count = |c: &str| entries.iter().filter(|e| e.class == c).count();
    let mut t = format!(
        "{}{}: {}\n",
        plural(entries.len(), "picture", "pictures"),
        match only {
            Some(id) => format!(" of element {id}"),
            None => " art.txt draws".to_owned(),
        },
        CLASSES
            .iter()
            .map(|c| format!("{} {c}", count(c)))
            .collect::<Vec<_>>()
            .join("; ")
    );
    let heads = [
        (
            RECORDED,
            "recorded (the record's hash is the file's; rebuild not checked yet)",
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
                (RECORDED | ADOPTED, _) => format!("  {}  element {id}\n", e.file),
                (_, Some(now)) => format!(
                    "  {}  element {id}: recorded {rec}, the file is {}\n",
                    e.file,
                    short(now)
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
    let problems: Vec<String> = inv.problems.iter().filter(mine).cloned().collect();
    list("records with something wrong", &problems);
    t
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
fn as_art_names(file: &str) -> String {
    let f = file.replace('\\', "/");
    let f = f.strip_prefix("./").unwrap_or(&f);
    f.strip_prefix("theme/").unwrap_or(f).to_owned()
}

struct AdoptArgs<'a> {
    files: &'a [String],
    id: Option<&'a str>,
    why: Option<WhyArg>,
    made_by: Option<&'a str>,
    all_unrecorded: bool,
    write: bool,
}

fn adopt(f: &Folders, a: &AdoptArgs) -> Result<Outcome> {
    if a.files.is_empty() && !a.all_unrecorded {
        bail!("name the pictures to adopt (as art.txt names them), or give --all-unrecorded");
    }
    let inv = inventory(f)?;
    let mut files: Vec<String> = Vec::new();
    for raw in a.files {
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
    // What made it: a script kept in the source folder gives its hash.
    let made_by = a.made_by.unwrap_or("").trim().to_owned();
    let script = Some(made_by.as_str())
        .filter(|m| !m.is_empty() && !m.starts_with('/') && !m.split('/').any(|p| p == ".."))
        .map(|m| f.src.join(m))
        .filter(|p| p.is_file());
    let script_sha256 = match &script {
        Some(p) => element::sha_of(&fs::read(p).with_context(|| p.display().to_string())?),
        None => String::new(),
    };
    let why = a.why.map_or(
        if script.is_some() {
            element::Why::Script
        } else {
            element::Why::Lost
        },
        WhyArg::why,
    );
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
    let exists = |id: &str| element::record_path(&f.src, id).exists();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    match a.id {
        Some(id) => {
            if !element::id_ok(id) {
                bail!("{id:?} can't name an element: lower-case letters, digits, `-`, `_` and `.`");
            }
            if exists(id) {
                bail!(
                    "element {id} has a record, {}: adopt writes a new record and changes none",
                    element::record_path(&f.src, id).display()
                );
            }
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
    for (id, files) in groups {
        let r = Record {
            id,
            scene: String::new(),
            note: String::new(),
            source: Source::Adopted(element::Adopted {
                why,
                made_by: made_by.clone(),
                script_sha256: script_sha256.clone(),
                near: None,
            }),
            steps: Vec::new(),
            outputs: files.iter().map(output).collect::<Result<_>>()?,
            approved: None,
        };
        let wrong = element::problems(&r);
        if !wrong.is_empty() {
            bail!("{}: {}", r.id, wrong.join("; "));
        }
        records.push(r);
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
            why.word(),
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

pub fn run(cmd: &ElementCmd, _paths: &Paths) -> Result<Outcome> {
    match cmd {
        ElementCmd::Check {
            game,
            theme,
            only,
            strict,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            let inv = inventory(&f)?;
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
            let text = check_text(&inv, &entries, only.as_deref());
            let counts: BTreeMap<&str, usize> = CLASSES
                .iter()
                .map(|c| (*c, entries.iter().filter(|e| e.class == *c).count()))
                .collect();
            let failing = entries.iter().any(|e| STRICT.contains(&e.class));
            let mut o = Outcome::ok(
                json!({
                    "theme": f.theme,
                    "src": f.src,
                    "counts": counts,
                    "pictures": entries,
                    "undrawn": inv.undrawn,
                    "stale": inv.stale,
                    "problems": inv.problems,
                    "rebuild_checked": false,
                    "strict": strict,
                }),
                text,
            );
            o.exit = u8::from(*strict && failing);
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
                    format!("{} (not run yet)", plural(r.steps.len(), "step", "steps"))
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
            all_unrecorded,
            write,
            src,
            theme_dir,
        } => {
            let f = folders(game, theme, theme_dir.as_ref(), src.as_ref())?;
            adopt(
                &f,
                &AdoptArgs {
                    files,
                    id: id.as_deref(),
                    why: *why,
                    made_by: made_by.as_deref(),
                    all_unrecorded: *all_unrecorded,
                    write: *write,
                },
            )
        }
    }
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
            source: Source::Drawn(element::Drawn {
                canvas: [8, 5],
                draw: vec![element::Shape::Fill {
                    color: "1e0a0a".into(),
                }],
            }),
            steps: Vec::new(),
            outputs: vec![out("lamp", element::SOURCE, 1, sha("lamp"))],
            approved: None,
        };
        let door = Record {
            id: "door".into(),
            scene: String::new(),
            note: String::new(),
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
            approved: None,
        };
        let adopted = |name: &str, n: u32| Record {
            id: name.to_owned(),
            scene: String::new(),
            note: String::new(),
            source: Source::Adopted(element::Adopted {
                why: element::Why::Hand,
                made_by: String::new(),
                script_sha256: String::new(),
                near: None,
            }),
            steps: Vec::new(),
            outputs: vec![out(name, element::SHIPPED, n, sha(name))],
            approved: None,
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
            all_unrecorded: all,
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
        for c in CLASSES {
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
        assert!(o.text.contains("rebuild not checked yet"), "{}", o.text);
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
        assert!(s.text.starts_with("cup: adopted source, no steps, 1 output\n\nformat = \"gp-element 1\"\nid = \"cup\"\n"), "{}", s.text);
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
            all_unrecorded: false,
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
}
