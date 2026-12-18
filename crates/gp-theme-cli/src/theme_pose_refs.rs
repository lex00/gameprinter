//! `gp theme pose refs`: the pictures of the original a theme's pose
//! records name, made again from the player's own ROM and proved by hash
//! (GitHub issue 129).
//!
//! A pose's record names each reference its calls sent by sha256. The
//! reference tagged `orig` is the original's own sprite for the cell,
//! enlarged on flat magenta, and `outline` is its silhouette. Both show the
//! original game's art, so neither is kept in a repo: a copy of a run in a
//! theme's source has the records and no such picture. This command draws
//! each one again by the steps `gp theme generate --enhance` drew it with
//! ([`crate::theme_board::piece`], then
//! [`crate::theme_generate::sent_pictures`]) and compares the sha256 of
//! what it made with the record's.
//!
//! What a picture was drawn with comes from two places. A call made by a
//! gp with this command writes a line for the pair it sent in
//! `poses/CELL.origs.jsonl` ([`Made`]): the parts, the scale, the turn,
//! the ratio, the figure box and the theme's cut rules. A record from
//! before has no such line, so the few values the code has used are tried
//! in turn until the bytes match, and the report says which did.
//!
//! Nothing is written without `--write`. With it, a picture whose bytes
//! have the recorded sha256 goes into the home run's `kept/SHA.png` when it
//! is missing there. The home run is the only place written, and a home run
//! inside a repository or under a theme's `-src` folder is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_generate::{Cell, Sending, piece_parts, piece_scale, sent_pictures};

/// What made one `orig` and its `outline`: a line of
/// `poses/CELL.origs.jsonl`, written when a call sends them. It holds no
/// pixel of the original and no path of the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// The sha256 of the `orig` sent.
    pub sha256: String,
    /// The sha256 of the `outline` made beside it.
    pub outline: String,
    /// The pictures drawn, as `gp theme look piece` takes them.
    pub parts: Vec<String>,
    /// The least size of the piece, in the game's pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<[u32; 2]>,
    /// The piece's width over its cell's, which the figure box is
    /// followed by (`Sending::piece_k`). It is the scale the piece was
    /// drawn at only when no part reaches past the cell's size.
    pub scale: u32,
    /// The scale `gp theme look piece` drew the piece at, as it said.
    /// None when it was not read: the piece is then drawn again at the
    /// scale that command chooses itself, as the call drew it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<u32>,
    #[serde(default)]
    pub rotate: u32,
    #[serde(default)]
    pub gray: bool,
    /// The ratio asked of the model: it sets the padding and the size.
    pub ratio: String,
    /// Whether the two were enlarged to the output's size.
    pub enlarge: bool,
    /// Whether the outline is a guide, the shape in grey with the
    /// original's dark lines inside (`Sending::lines`). Not written when
    /// it is the flat black shape, as every line before it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lines: bool,
    /// The ground the piece was sent on in magenta's place
    /// (`Sending::ground`); none for magenta, as every line before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
    /// The theme's cut rules the piece was drawn through, as lines of an
    /// art.txt; none for a piece drawn through no theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<String>>,
    /// gp's version.
    #[serde(default)]
    pub gp: String,
}

/// Where a pose's lines of [`Made`] are.
pub(crate) fn made_path(run: &Path, cell: &str) -> PathBuf {
    run.join("poses")
        .join(format!("{}.origs.jsonl", pose::safe(cell)))
}

/// A pose's lines of [`Made`].
pub(crate) fn read_made(run: &Path, cell: &str) -> Vec<Made> {
    fs::read_to_string(made_path(run, cell))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds a line for a pair a call sends, once for each pair.
pub fn note_made(run: &Path, cell: &str, m: &Made) -> std::io::Result<()> {
    if read_made(run, cell).contains(m) {
        return Ok(());
    }
    // The shared append: the line and its end in one write, on a line of
    // its own after an unfinished tail (GitHub issue 118).
    gp_evidence::jsonl::append_value(&made_path(run, cell), m)
}

/// The sha256 of bytes, in hex.
pub(crate) fn sha_of(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// The line of a pair as `gp theme generate --enhance` sends it, from the
/// pictures it made and what it made them with.
pub(crate) fn made_of(
    sent: &crate::theme_generate::SentPictures,
    how: &Sending,
    parts: &[String],
    least: Option<[u32; 2]>,
    rules: Option<Vec<String>>,
    drawn: Option<u32>,
) -> Made {
    Made {
        drawn,
        sha256: sha_of(&sent.piece.png()),
        outline: sha_of(&sent.outline.png()),
        parts: parts.to_vec(),
        least,
        scale: how.piece_k,
        rotate: how.rotate,
        gray: how.gray,
        ratio: sent.ratio.clone(),
        enlarge: how.enlarge,
        lines: how.lines,
        ground: how.ground,
        figure_box: how.figure_box,
        rules,
        gp: pose::GP_VERSION.to_owned(),
    }
}

/// One piece asked of the ROM.
pub(crate) struct Ask<'a> {
    pub parts: &'a [String],
    pub least: Option<[u32; 2]>,
    /// Times the game's size; None for `gp theme look piece`'s own choice.
    pub scale: Option<u32>,
    /// The folder `gp theme look sheet` wrote, for each picture's colours.
    pub sheet: Option<&'a Path>,
    /// A theme folder whose cut rules the piece is drawn through.
    pub rules: Option<&'a Path>,
}

/// What draws a piece: `gp theme look piece` on the player's ROM, or a
/// test's stand-in.
pub(crate) type Draw<'a> = dyn Fn(&Ask) -> Result<Rgba, String> + 'a;

/// Where a check reads and what it tries.
pub(crate) struct Plan {
    /// The run whose records are read.
    pub records: PathBuf,
    /// The home's run, the only place a picture is written.
    pub home_run: PathBuf,
    /// The sheet folders tried, in turn; None is the home's own.
    pub sheets: Vec<Option<PathBuf>>,
    /// The themes whose cut rules are tried, in turn; None is no theme.
    pub themes: Vec<Option<PathBuf>>,
    /// The turns and grays tried, in turn.
    pub rotates: Vec<u32>,
    pub grays: Vec<bool>,
    /// The model the run's calls go to, for a pose whose record names none.
    pub model: String,
    /// The poses asked for; empty for every pose of the run.
    pub cells: Vec<String>,
    pub write: bool,
}

/// How a picture was made when its bytes matched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct How {
    /// Whether a line of `poses/CELL.origs.jsonl` said it, with no search.
    pub recorded: bool,
    pub scale: u32,
    pub rotate: u32,
    pub gray: bool,
    pub ratio: String,
    /// The theme whose cut rules were used: a folder, `recorded` or `none`.
    pub rules: String,
    /// The sheet folder the colours came from, or `home` for the home's.
    pub sheet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
}

impl How {
    fn words(&self) -> String {
        let mut t = format!("{} times the game's size, ratio {}", self.scale, self.ratio);
        if self.rotate != 0 {
            t.push_str(&format!(", turned {}", self.rotate));
        }
        if self.gray {
            t.push_str(", gray");
        }
        if let Some([x, y, w, h]) = self.figure_box {
            t.push_str(&format!(", figure box {x},{y} {w} by {h}"));
        }
        t.push_str(&format!(
            ", cut rules: {}, colours: {}",
            self.rules, self.sheet
        ));
        t.push_str(if self.recorded {
            "; as recorded"
        } else {
            "; found by trying"
        });
        t
    }
}

/// One reference of a pose's record, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Line {
    pub cell: String,
    pub tag: String,
    /// The sha256 the record names.
    pub sha256: String,
    /// `equal`, `different` or `cannot`.
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub how: Option<How>,
    /// What was made, when it is not the recorded picture: its sha256, its
    /// size in pixels and in bytes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub made_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_size: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_bytes: Option<u64>,
    /// The recorded picture's size, when the home run has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_size: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_bytes: Option<u64>,
    /// Why it cannot be made.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// Whether the home run has the picture under its hash.
    pub in_home: bool,
    /// Whether this call wrote it there.
    pub written: bool,
}

/// What a record names of the original, for one pose.
#[derive(Default)]
struct Wanted {
    /// Each `orig` by sha256.
    origs: BTreeSet<String>,
    /// Each `outline` by sha256, with the figure box it was cut from.
    outlines: BTreeMap<String, Option<[u32; 4]>>,
    /// The ratios the pose's calls asked for.
    ratios: Vec<String>,
    /// The models the pose's calls went to.
    models: Vec<String>,
}

fn push_once(v: &mut Vec<String>, s: &str) {
    if !s.is_empty() && !v.iter().any(|x| x == s) {
        v.push(s.to_owned());
    }
}

/// The references of the original a pose's record and candidates name.
fn wanted(run: &Path, cell: &str) -> Wanted {
    let mut w = Wanted::default();
    let take = |w: &mut Wanted, refs: &[pose::SentRef]| {
        for r in refs {
            match r.from.as_str() {
                "orig" => {
                    w.origs.insert(r.sha256.clone());
                }
                "outline" => {
                    w.outlines.insert(r.sha256.clone(), r.figure_box);
                }
                _ => {}
            }
        }
    };
    if let Some(r) = pose::read(run, cell) {
        push_once(&mut w.models, &r.model);
        if let Some(a) = &r.approved_recipe {
            push_once(&mut w.models, &a.model);
            if let Some(s) = a.settings.get() {
                push_once(&mut w.ratios, s.get("ratio").map_or("", String::as_str));
            }
            if let Some(refs) = a.references.get() {
                take(&mut w, refs);
            }
        }
    }
    for c in pose::candidates(run, cell) {
        if c.references.is_empty() {
            continue;
        }
        push_once(&mut w.models, &c.model);
        push_once(
            &mut w.ratios,
            c.settings.get("ratio").map_or("", String::as_str),
        );
        take(&mut w, &c.references);
    }
    w
}

/// The poses of a run with a record, in order of their names, and each
/// record file refused for its format line (gp_theme::record_format: one a
/// newer gp wrote), with why. A refused record is no pose of the list.
fn cells_of(run: &Path) -> (Vec<String>, Vec<(PathBuf, String)>) {
    let mut refused = Vec::new();
    let mut cells: Vec<String> = fs::read_dir(pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter_map(
            |p| match gp_theme_records::picture::read_pose(&fs::read_to_string(&p).ok()?) {
                Ok(r) => r,
                Err(e) => {
                    if e.starts_with("its format is") {
                        refused.push((p, e));
                    }
                    None
                }
            },
        )
        .map(|r| r.cell)
        .filter(|c| !c.is_empty())
        .collect();
    cells.sort();
    cells.dedup();
    refused.sort();
    (cells, refused)
}

/// The cells of the run's sheets, by name.
fn sheet_cells(run: &Path) -> Result<BTreeMap<String, Cell>, String> {
    let f = gp_mcp::pose::real(&run.join("sheets").join("sheets.json"));
    let v: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&f)
            .map_err(|_| format!("{} is not there", f.display()))?,
    )
    .map_err(|e| format!("{}: {e}", f.display()))?;
    let mut out = BTreeMap::new();
    for sh in v["sheets"].as_array().into_iter().flatten() {
        let cells: Vec<Cell> = serde_json::from_value(sh["cells"].clone())
            .map_err(|e| format!("{}: {e}", f.display()))?;
        for c in cells {
            out.insert(c.cell.clone(), c);
        }
    }
    Ok(out)
}

/// A PNG's size, read from its bytes' header.
fn png_dims(b: &[u8]) -> Option<[u32; 2]> {
    let n = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    (b.get(..8)? == b"\x89PNG\r\n\x1a\n").then_some(())?;
    Some([n(16)?, n(20)?])
}

/// Why a folder may hold no picture of the original, if it may not: it is
/// inside a repository, or under a theme's `-src` folder.
pub(crate) fn no_place_for_originals(dir: &Path) -> Option<String> {
    let whole = crate::theme_board::existing(dir);
    let whole = whole.canonicalize().unwrap_or(whole);
    for d in [dir, whole.as_path()] {
        if let Some(c) = d
            .components()
            .find(|c| c.as_os_str().to_string_lossy().ends_with("-src"))
        {
            return Some(format!(
                "{} is under a theme's source folder ({}): a picture of the original never goes there",
                dir.display(),
                c.as_os_str().to_string_lossy()
            ));
        }
    }
    crate::theme_board::in_repo(&whole).map(|repo| {
        format!(
            "{} is inside the repository {}: a picture of the original never goes in a repo",
            dir.display(),
            repo.display()
        )
    })
}

/// Puts a picture in a run's `kept/SHA.png`. Refused when the bytes do not
/// have that sha256, and when the run may hold no picture of the original.
pub(crate) fn put(run: &Path, sha: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let is = sha_of(bytes);
    if is != sha {
        return Err(format!(
            "refused: the picture made has sha256 {is} and the record names {sha}; nothing is kept under a hash its bytes do not have"
        ));
    }
    if let Some(why) = no_place_for_originals(run) {
        return Err(format!("refused: {why}"));
    }
    let dir = run.join("kept");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The folder written, by its real path: `kept` may be a link to a
    // place the run's own path does not show.
    let real = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    if let Some(why) = no_place_for_originals(&real) {
        return Err(format!("refused: {why}"));
    }
    let to = real.join(format!("{}.png", pose::safe(sha)));
    // A name of this write's own, so two runs never write one file.
    let tmp = tempfile::Builder::new()
        .prefix(&format!(".{}.", pose::safe(sha)))
        .suffix(".part")
        .tempfile_in(&real)
        .map_err(|e| format!("{}: {e}", real.display()))?;
    fs::write(tmp.path(), bytes).map_err(|e| format!("{}: {e}", tmp.path().display()))?;
    tmp.persist(&to)
        .map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(to)
}

/// The steps after the piece is drawn, and the words for where it came
/// from.
struct Steps {
    rotate: u32,
    gray: bool,
    ratio: String,
    enlarge: bool,
    lines: bool,
    ground: Option<[u8; 3]>,
    recorded: bool,
    rules: String,
    sheet: String,
}

/// A picture made, with how.
struct Got {
    bytes: Vec<u8>,
    size: [u32; 2],
    how: How,
}

/// The state of one pose's check as it goes.
#[derive(Default)]
struct Found {
    /// Each wanted sha256 matched, with the bytes that have it.
    equal: BTreeMap<String, Got>,
    /// The first `orig` made, and the first `outline` for each figure box.
    first_orig: Option<Got>,
    first_outline: BTreeMap<Option<[u32; 4]>, Got>,
    /// The first reason no piece was drawn.
    error: Option<String>,
}

/// Makes a pose's pair from a piece (`raw`, `piece_k` pixels a game pixel)
/// by one set of steps and keeps what matches.
fn try_steps(raw: &Rgba, piece_k: u32, w: &Wanted, s: &Steps, found: &mut Found) {
    // The outline's figure boxes: none, and each the record names.
    let mut boxes: Vec<Option<[u32; 4]>> = vec![None];
    for b in w.outlines.values() {
        if !boxes.contains(b) {
            boxes.push(*b);
        }
    }
    for figure_box in boxes {
        let sent = sent_pictures(
            raw,
            &Sending {
                piece_k,
                figure_box,
                rotate: s.rotate,
                gray: s.gray,
                model: "",
                ratio: Some(&s.ratio),
                enlarge: s.enlarge,
                lines: s.lines,
                ground: s.ground,
            },
        );
        let got = |img: &Rgba, figure_box| Got {
            bytes: img.png(),
            size: [img.width, img.height],
            how: How {
                recorded: s.recorded,
                scale: piece_k,
                rotate: s.rotate,
                gray: s.gray,
                ratio: s.ratio.clone(),
                rules: s.rules.clone(),
                sheet: s.sheet.clone(),
                figure_box,
            },
        };
        // The figure box changes the outline alone.
        if figure_box.is_none() {
            let g = got(&sent.piece, None);
            let sha = sha_of(&g.bytes);
            if w.origs.contains(&sha) {
                found.equal.entry(sha).or_insert(g);
            } else if found.first_orig.is_none() {
                found.first_orig = Some(g);
            }
        }
        let g = got(&sent.outline, figure_box);
        let sha = sha_of(&g.bytes);
        if w.outlines.contains_key(&sha) {
            found.equal.entry(sha).or_insert(g);
        } else {
            found.first_outline.entry(figure_box).or_insert(g);
        }
    }
}

/// Whether every reference the record names is matched.
fn all_found(w: &Wanted, found: &Found) -> bool {
    w.origs
        .iter()
        .chain(w.outlines.keys())
        .all(|s| found.equal.contains_key(s))
}

/// The scales tried for a record with no line of its own: `gp theme look
/// piece`'s own choice, then each whole scale the code has allowed.
const SCALES: [Option<u32>; 9] = [
    None,
    Some(4),
    Some(1),
    Some(2),
    Some(3),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
];

/// A theme's cut rules as a folder a piece is drawn through, with the
/// words that name it.
type Rules = (String, Option<PathBuf>);

fn sheet_word(sheet: Option<&PathBuf>) -> String {
    sheet.map_or_else(
        || "the home's sheet".to_owned(),
        |s| s.display().to_string(),
    )
}

/// The pair by each line the calls wrote for it: all but the colours is in
/// the line, so only the sheet folders are tried.
fn by_lines(plan: &Plan, cell: &str, w: &Wanted, draw: &Draw, scratch: &Path, found: &mut Found) {
    for (i, m) in read_made(&plan.records, cell).iter().enumerate() {
        if !w.origs.contains(&m.sha256) && !w.outlines.contains_key(&m.outline) {
            continue;
        }
        let rules = match &m.rules {
            Some(lines) => {
                let d = scratch.join(format!("line-{}-{i}", pose::safe(cell)));
                let t = d.join("theme");
                if fs::create_dir_all(&t).is_err()
                    || fs::write(t.join("art.txt"), lines.join("\n") + "\n").is_err()
                {
                    continue;
                }
                Some(d)
            }
            None => None,
        };
        // The line's own figure box is the one its outline was cut from.
        let mut here = Wanted {
            origs: w.origs.clone(),
            outlines: w.outlines.clone(),
            ..Wanted::default()
        };
        here.outlines.insert(m.outline.clone(), m.figure_box);
        for sheet in &plan.sheets {
            match draw(&Ask {
                parts: &m.parts,
                least: m.least,
                scale: m.drawn,
                sheet: sheet.as_deref(),
                rules: rules.as_deref(),
            }) {
                Ok(raw) => try_steps(
                    &raw,
                    m.scale,
                    &here,
                    &Steps {
                        rotate: m.rotate,
                        gray: m.gray,
                        ratio: m.ratio.clone(),
                        enlarge: m.enlarge,
                        lines: m.lines,
                        ground: m.ground,
                        recorded: true,
                        rules: if rules.is_some() { "recorded" } else { "none" }.to_owned(),
                        sheet: sheet_word(sheet.as_ref()),
                    },
                    found,
                ),
                Err(e) => {
                    found.error.get_or_insert(e);
                }
            }
            if found.equal.contains_key(&m.sha256) {
                break;
            }
        }
    }
}

/// The pair by trying: the cell's pictures from the sheets, and each value
/// the code has used, in turn, until every reference is matched.
fn by_trying(
    plan: &Plan,
    c: &Cell,
    w: &Wanted,
    rules: &[Rules],
    draw: &Draw,
    found: &mut Found,
) -> Result<(), String> {
    let parts = piece_parts(c, &BTreeSet::new());
    if parts.iter().all(|p| !p.starts_with("sprite-")) {
        return Err(format!(
            "no recorded parameters: {} names no board sprite in the run's sheets/sheets.json",
            c.cell
        ));
    }
    let least = (!c.parts.is_empty()).then_some(c.size);
    let size = if c.size == [0, 0] { [32, 32] } else { c.size };
    let mut ratios = w.ratios.clone();
    for m in w.models.iter().chain([&plan.model]) {
        if !m.is_empty() {
            push_once(
                &mut ratios,
                crate::theme_generate::enhance_ratio(m, size[0], size[1]),
            );
        }
    }
    push_once(&mut ratios, "auto_1k");
    for (word, theme) in rules {
        for sheet in &plan.sheets {
            // The scale `gp theme look piece` chose itself, so no named
            // scale draws the same piece twice.
            let mut own = None;
            for scale in SCALES {
                if scale.is_some() && scale == own {
                    continue;
                }
                let raw = match draw(&Ask {
                    parts: &parts,
                    least,
                    scale,
                    sheet: sheet.as_deref(),
                    rules: theme.as_deref(),
                }) {
                    Ok(r) => r,
                    Err(e) => {
                        found.error.get_or_insert(e);
                        // No piece at its own scale: none at any other.
                        if scale.is_none() {
                            break;
                        }
                        continue;
                    }
                };
                let piece_k = piece_scale(c.size, raw.width);
                if scale.is_none() {
                    own = Some(piece_k);
                }
                for &rotate in &plan.rotates {
                    for &gray in &plan.grays {
                        for ratio in &ratios {
                            // The flat black shape, then the guide.
                            for lines in [false, true] {
                                try_steps(
                                    &raw,
                                    piece_k,
                                    w,
                                    &Steps {
                                        rotate,
                                        gray,
                                        ratio: ratio.clone(),
                                        enlarge: true,
                                        lines,
                                        ground: None,
                                        recorded: false,
                                        rules: word.clone(),
                                        sheet: sheet_word(sheet.as_ref()),
                                    },
                                    found,
                                );
                                if all_found(w, found) {
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Checks one pose: each `orig` and `outline` its record names.
fn check_cell(
    plan: &Plan,
    cell: &str,
    cells: &Result<BTreeMap<String, Cell>, String>,
    rules: &[Rules],
    draw: &Draw,
    scratch: &Path,
) -> Vec<Line> {
    let w = wanted(&plan.records, cell);
    let home_file = |sha: &str| {
        plan.home_run
            .join("kept")
            .join(format!("{}.png", pose::safe(sha)))
    };
    let all: Vec<(&str, &String)> = w
        .origs
        .iter()
        .map(|s| ("orig", s))
        .chain(w.outlines.keys().map(|s| ("outline", s)))
        .collect();
    let mut found = Found::default();
    by_lines(plan, cell, &w, draw, scratch, &mut found);
    // Why nothing can be tried for what the lines left, if nothing can.
    let mut no_way = None;
    if !all_found(&w, &found) {
        let tried = match cells {
            Err(e) => Err(format!(
                "no recorded parameters: {e}, and it names each pose's pictures"
            )),
            Ok(m) => match m.get(cell) {
                None => Err(format!(
                    "no recorded parameters: {cell} is no cell of the run's sheets/sheets.json, which names each pose's pictures"
                )),
                Some(c) => by_trying(plan, c, &w, rules, draw, &mut found),
            },
        };
        no_way = tried.err();
    }
    let mut lines = Vec::new();
    for (tag, sha) in all {
        let mut l = Line {
            cell: cell.to_owned(),
            tag: tag.to_owned(),
            sha256: sha.clone(),
            // In the home when the file there has these bytes: a file
            // of that name with other bytes is not the picture.
            in_home: fs::read(home_file(sha)).is_ok_and(|b| sha_of(&b) == *sha),
            ..Line::default()
        };
        let first = if tag == "orig" {
            found.first_orig.as_ref()
        } else {
            found
                .first_outline
                .get(&w.outlines[sha])
                .or_else(|| found.first_outline.get(&None))
        };
        if let Some(g) = found.equal.get(sha) {
            l.state = "equal".into();
            l.how = Some(g.how.clone());
            l.made_size = Some(g.size);
            l.made_bytes = Some(g.bytes.len() as u64);
            if plan.write && !l.in_home {
                match put(&plan.home_run, sha, &g.bytes) {
                    Ok(_) => {
                        l.written = true;
                        l.in_home = true;
                    }
                    Err(e) => l.why = e,
                }
            }
        } else if let Some(g) = first {
            l.state = "different".into();
            l.made_sha256 = sha_of(&g.bytes);
            l.made_size = Some(g.size);
            l.made_bytes = Some(g.bytes.len() as u64);
            l.how = Some(g.how.clone());
            if let Ok(b) = fs::read(home_file(sha)) {
                l.kept_size = png_dims(&b);
                l.kept_bytes = Some(b.len() as u64);
            }
            if plan.write {
                l.why = "refused: the picture made is not the one the record names, so nothing is written for it".into();
            }
        } else {
            l.state = "cannot".into();
            l.why = no_way
                .clone()
                .or_else(|| found.error.clone())
                .unwrap_or_else(|| "no piece was drawn".to_owned());
        }
        lines.push(l);
    }
    lines
}

/// Checks the poses a plan names: each `orig` and `outline` their records
/// name, made again by `draw` and compared by sha256. With the plan's
/// `write`, each equal picture missing in the home run is put there; that
/// is all it writes.
pub(crate) fn check(plan: &Plan, draw: &Draw) -> Result<Vec<Line>> {
    if plan.write
        && let Some(why) = no_place_for_originals(&plan.home_run)
    {
        bail!("--write refused: {why}");
    }
    let (known, refused) = cells_of(&plan.records);
    for (f, why) in &refused {
        let named = plan.cells.iter().any(|c| {
            f.file_stem()
                .is_some_and(|s| s.to_string_lossy() == pose::safe(c))
        });
        if named {
            bail!("{}: {why}", f.display());
        }
        eprintln!("{}: not checked: {why}", f.display());
    }
    for c in &plan.cells {
        if !known.contains(c) {
            bail!(
                "{c}: no pose of that name has a record in {}",
                plan.records.join("poses").display()
            );
        }
    }
    let named = if plan.cells.is_empty() {
        known
    } else {
        plan.cells.clone()
    };
    let scratch = tempfile::tempdir()?;
    // Each theme's cut rules alone, in a folder of the scratch: never its
    // own new pictures.
    let mut views = Vec::new();
    let mut rules: Vec<Rules> = Vec::new();
    for t in &plan.themes {
        match t {
            Some(t) => {
                if let Ok(v) = crate::theme_generate::cut_rules_only(t, scratch.path()) {
                    rules.push((t.display().to_string(), Some(v.0.clone())));
                    views.push(v);
                }
            }
            None => rules.push(("none".to_owned(), None)),
        }
    }
    let cells = sheet_cells(&plan.records);
    let mut lines = Vec::new();
    for cell in &named {
        lines.extend(check_cell(plan, cell, &cells, &rules, draw, scratch.path()));
    }
    drop(views);
    Ok(lines)
}

/// What `gp theme pose refs` says: a line for each reference, then the
/// counts.
pub(crate) fn text(lines: &[Line], plan: &Plan) -> String {
    let short = |s: &str| gp_mcp::pose::sha12(s).to_owned();
    let by = |s: Option<[u32; 2]>| s.map_or_else(String::new, |[w, h]| format!("{w} by {h}"));
    let mut t = String::new();
    for l in lines {
        let head = format!("{} @{} {}", l.cell, l.tag, short(&l.sha256));
        match l.state.as_str() {
            "equal" => {
                let place = if l.written {
                    format!(
                        "written to {}",
                        plan.home_run
                            .join("kept")
                            .join(format!("{}.png", l.sha256))
                            .display()
                    )
                } else if l.in_home {
                    "in the home run".to_owned()
                } else if l.why.is_empty() {
                    "missing in the home run".to_owned()
                } else {
                    l.why.clone()
                };
                t.push_str(&format!(
                    "{head}: made and equal, {} ({}); {place}\n",
                    by(l.made_size),
                    l.how.as_ref().map(How::words).unwrap_or_default()
                ));
            }
            "different" => {
                t.push_str(&format!(
                    "{head}: made and different: made {} ({}, {} bytes), recorded {}{}{}\n",
                    l.made_sha256,
                    by(l.made_size),
                    l.made_bytes.unwrap_or(0),
                    l.sha256,
                    match (l.kept_size, l.kept_bytes) {
                        (s @ Some(_), Some(b)) => format!(" ({}, {b} bytes)", by(s)),
                        _ => " (its size is not known: the home run does not have it)".to_owned(),
                    },
                    if l.why.is_empty() {
                        String::new()
                    } else {
                        format!("; {}", l.why)
                    }
                ));
            }
            _ => t.push_str(&format!("{head}: cannot be made: {}\n", l.why)),
        }
    }
    for tag in ["orig", "outline"] {
        let of: Vec<&Line> = lines.iter().filter(|l| l.tag == tag).collect();
        if of.is_empty() {
            continue;
        }
        let n = |s: &str| of.iter().filter(|l| l.state == s).count();
        t.push_str(&format!(
            "{} of {} {tag} pictures made and equal, {} different, {} cannot be made; {} in the home run\n",
            n("equal"),
            of.len(),
            n("different"),
            n("cannot"),
            of.iter().filter(|l| l.in_home).count()
        ));
    }
    if lines.is_empty() {
        t.push_str("no record of this run names a picture of the original\n");
    }
    let missing = lines
        .iter()
        .filter(|l| l.state == "equal" && !l.in_home)
        .count();
    let written = lines.iter().filter(|l| l.written).count();
    if plan.write {
        t.push_str(&format!(
            "{written} written to {}\n",
            plan.home_run.join("kept").display()
        ));
    } else if missing > 0 {
        t.push_str(&format!(
            "{missing} equal and missing in the home run; nothing was written: give --write\n"
        ));
    } else {
        t.push_str("nothing was written\n");
    }
    t
}

/// The arguments of `gp theme pose refs`.
pub(crate) struct RefsArgs<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub cells: &'a [String],
    pub write: bool,
    pub run: Option<&'a Path>,
    pub sheet: Option<&'a Path>,
    pub rules: Option<&'a Path>,
    pub rom: Option<&'a Path>,
}

/// Whether a folder is a theme with an art.txt to read cut rules from.
fn has_rules(t: &Path) -> bool {
    t.join("theme").join("art.txt").is_file()
}

/// The options the run's last enhance call was made with, as every reader
/// reads them (crate::theme_pose_editor::enhance_args_in: a source's
/// `$GP_HOME` and relative paths made whole); null when it kept none.
fn last_args(records: &Path, home: &Path) -> Value {
    crate::theme_pose_editor::enhance_args_in(records, Some(home))
        .ok()
        .and_then(|a| serde_json::to_value(a).ok())
        .unwrap_or(Value::Null)
}

/// `gp theme pose refs`.
pub(crate) fn run(a: &RefsArgs, paths: &Paths) -> Result<Outcome> {
    let home_run = pose::run_dir(&paths.home, a.game, a.theme);
    let game_dir = crate::theme_kit::template_dir(Path::new(a.game))?;
    // The records: the copy named, else the home's run, else the copy in
    // the theme's source beside the game.
    let source = pose::source_run(&game_dir.join("themes").join(format!("{}-src", a.theme)));
    let records = match a.run {
        Some(r) => r.to_owned(),
        None if home_run.join("poses").is_dir() => home_run.clone(),
        None if source.join("poses").is_dir() => source,
        None => bail!(
            "no run of that theme: neither {} nor {} has pose records; name a copy with --run",
            home_run.display(),
            source.display()
        ),
    };
    if !records.join("poses").is_dir() {
        bail!("{} has no pose records", records.display());
    }
    // What the run's last enhance call was made with, where the folders
    // it names are on this machine.
    let last = last_args(&records, &paths.home);
    let dir_of = |k: &str| last[k].as_str().map(PathBuf::from);
    let mut sheets: Vec<Option<PathBuf>> = Vec::new();
    let mut themes: Vec<Option<PathBuf>> = Vec::new();
    match a.sheet {
        Some(s) => sheets.push(Some(s.to_owned())),
        None => {
            if let Some(s) = dir_of("sheet").filter(|s| s.is_dir()) {
                sheets.push(Some(s));
            }
            sheets.push(None);
        }
    }
    match a.rules {
        Some(t) => themes.push(Some(t.to_owned())),
        None => {
            for t in [dir_of("theme"), Some(game_dir.join("themes").join(a.theme))]
                .into_iter()
                .flatten()
            {
                if has_rules(&t) && !themes.contains(&Some(t.clone())) {
                    themes.push(Some(t));
                }
            }
            themes.push(None);
        }
    }
    let mut rotates = vec![last["rotate"].as_u64().unwrap_or(0) as u32];
    if !rotates.contains(&0) {
        rotates.push(0);
    }
    let mut grays = vec![last["gray"].as_bool().unwrap_or(false)];
    if !grays.contains(&false) {
        grays.push(false);
    }
    let plan = Plan {
        records,
        home_run,
        sheets,
        themes,
        rotates,
        grays,
        model: last["enhance_model"].as_str().unwrap_or("").to_owned(),
        cells: a.cells.to_vec(),
        write: a.write,
    };
    // A piece is drawn outside any repo and read back: a folder of the
    // system's own for the length of the command.
    let out = tempfile::tempdir()?;
    let file = out.path().join("piece.png");
    let draw = |ask: &Ask| -> Result<Rgba, String> {
        crate::theme_board::piece(
            &game_dir, a.rom, ask.parts, ask.scale, ask.sheet, ask.least, ask.rules, &file, paths,
        )
        .map_err(|e| format!("{e:#}"))?;
        Rgba::load(&file).map_err(|e| format!("{}: {e}", file.display()))
    };
    let lines = check(&plan, &draw)?;
    let t = text(&lines, &plan);
    let bad = lines
        .iter()
        .any(|l| l.state != "equal" || !l.why.is_empty());
    Ok(Outcome {
        json: json!({
            "records": plan.records,
            "home_run": plan.home_run,
            "write": plan.write,
            "references": lines,
        }),
        text: t,
        exit: u8::from(bad),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 276: a source's kept options in the new form (a path
    /// in the home as `$GP_HOME/REST`, one in the checkout from the
    /// source) read as real paths.
    #[test]
    fn the_last_options_of_a_source_read_as_real_paths() {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: crate::theme_generate::GenerateArgs,
        }
        let d = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(d.path()).unwrap();
        let game = d.join("games/agame");
        let run = game.join("themes/alook-src/pose-run");
        fs::create_dir_all(run.join("poses")).unwrap();
        let mut v = serde_json::to_value(
            <Cli as clap::Parser>::parse_from(["gp", "../..", "--style", "paper", "--enhance"]).a,
        )
        .unwrap();
        v["game"] = serde_json::json!("../..");
        v["theme"] = serde_json::json!("../alook");
        v["sheet"] = serde_json::json!("$GP_HOME/work/theme-runs/agame/alook/sheet");
        fs::write(run.join("poses/enhance.json"), v.to_string()).unwrap();
        let home = d.join("home");
        let last = last_args(&run, &home);
        assert_eq!(
            last["sheet"].as_str(),
            home.join("work/theme-runs/agame/alook/sheet").to_str()
        );
        assert_eq!(last["theme"].as_str(), game.join("themes/alook").to_str());
    }

    /// A stand-in for `gp theme look piece`: a figure on flat magenta whose
    /// size follows the least size and the scale, whose colour follows the
    /// sheet folder's name and whose shape follows the cut rules' lines.
    fn stand_in(ask: &Ask) -> Result<Rgba, String> {
        let [w, h] = ask.least.unwrap_or([32, 32]);
        let k = ask.scale.unwrap_or(4);
        if w * k > 256 || h * k > 256 {
            return Err("the piece would be past 256 a side".into());
        }
        let rules = ask
            .rules
            .and_then(|t| fs::read_to_string(t.join("theme").join("art.txt")).ok())
            .unwrap_or_default();
        let cut = u32::from(rules.contains("recolor"));
        let tone = ask
            .sheet
            .and_then(|s| s.file_name())
            .map_or(40, |n| n.len() as u8);
        let mut img = Rgba::new(w * k, h * k);
        img.pixels.fill([255, 0, 255, 255]);
        for y in (4 + cut) * k..(h - 3) * k {
            for x in 5 * k..(w - 6 - ask.parts.len() as u32) * k {
                img.set(x, y, [tone, (x / k) as u8, (y / k) as u8, 255]);
            }
        }
        Ok(img)
    }

    const SHEETS: &str = r#"{"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
        {"cell": "R01", "slot": "entity.baker", "pictures": [["sprite-baker-01"]]},
        {"cell": "R02", "slot": "entity.baker", "size": [64, 32], "parts": [
            {"picture": "sprite-baker-02", "at": [0, 0]},
            {"picture": "sprite-baker-02", "at": [32, 0], "flip": true}]},
        {"cell": "T01", "slot": "tile.floor", "pictures": [["tile-floor-01"]]}
    ]}]}"#;

    /// The pair a call would send for a cell, by the real steps.
    fn pair(ask: &Ask, how: &Sending) -> (Vec<u8>, Vec<u8>) {
        let sent = sent_pictures(&stand_in(ask).unwrap(), how);
        (sent.piece.png(), sent.outline.png())
    }

    fn how(piece_k: u32, ratio: &str) -> Sending<'_> {
        Sending {
            piece_k,
            figure_box: None,
            rotate: 0,
            gray: false,
            model: "",
            ratio: Some(ratio),
            enlarge: true,
            lines: false,
            ground: None,
        }
    }

    /// A record naming an `orig` and an `outline` by hash, as an approval
    /// keeps them.
    fn record(run: &Path, cell: &str, ratio: &str, orig: &str, outline: &str) {
        let r = |tag: &str, sha: &str| pose::SentRef {
            tag: tag.to_owned(),
            sha256: sha.to_owned(),
            from: tag.to_owned(),
            ..pose::SentRef::default()
        };
        let rec = pose::Record {
            cell: cell.to_owned(),
            model: "seedream5.5".into(),
            approved_recipe: Some(pose::ApprovedRecipe {
                model: "seedream5.5".into(),
                settings: pose::Kept::Is(
                    [("ratio".to_owned(), ratio.to_owned())]
                        .into_iter()
                        .collect(),
                ),
                references: pose::Kept::Is(vec![r("orig", orig), r("outline", outline)]),
                ..pose::ApprovedRecipe::default()
            }),
            ..pose::Record::default()
        };
        pose::write(run, &rec).unwrap();
    }

    fn plan(records: &Path, home_run: &Path, write: bool) -> Plan {
        Plan {
            records: records.to_owned(),
            home_run: home_run.to_owned(),
            sheets: vec![None],
            themes: vec![None],
            rotates: vec![0],
            grays: vec![false],
            model: "seedream5.5".into(),
            cells: Vec::new(),
            write,
        }
    }

    /// Every file under a folder with its bytes.
    fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut todo = vec![dir.to_owned()];
        while let Some(d) = todo.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    todo.push(e.path());
                } else {
                    out.insert(e.path(), fs::read(e.path()).unwrap());
                }
            }
        }
        out
    }

    /// A run with two poses whose records name the pair the stand-in
    /// makes: R01 at the piece's own scale, R02 at three times the game's size
    /// padded to a square.
    fn run_of_two(run: &Path) -> [(Vec<u8>, Vec<u8>); 2] {
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(run.join("sheets/sheets.json"), SHEETS).unwrap();
        let one = ["sprite-baker-01@0,0".to_owned()];
        let two = [
            "sprite-baker-02@0,0".to_owned(),
            "sprite-baker-02@32,0,flipped".to_owned(),
        ];
        let ask = |parts, least, scale| Ask {
            parts,
            least,
            scale,
            sheet: None,
            rules: None,
        };
        let a = pair(&ask(&one, None, None), &how(4, "auto_1k"));
        let b = pair(&ask(&two, Some([64, 32]), Some(3)), &how(3, "1024:1024"));
        record(run, "R01", "auto_1k", &sha_of(&a.0), &sha_of(&a.1));
        record(run, "R02", "1024:1024", &sha_of(&b.0), &sha_of(&b.1));
        [a, b]
    }

    /// GitHub issue 289 (issue 118): a pose's candidate line and its refs
    /// line appended after a file whose last line has no newline (a
    /// writer cut off) each start a line of their own: two lines, not one
    /// joined line, and the new line reads.
    #[test]
    fn a_candidate_and_a_refs_line_after_an_unfinished_tail_are_lines_of_their_own() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        let result = d.path().join("made.png");
        fs::write(&result, b"a picture").unwrap();
        let cands = pose::candidates_path(&run, "R01");
        fs::create_dir_all(cands.parent().unwrap()).unwrap();
        fs::write(&cands, "{\"sha256\":\"half").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw him.",
            refs: Vec::new(),
        };
        let c = pose::add_candidate(&run, "R01", &result, &made).unwrap();
        let text = fs::read_to_string(&cands).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.starts_with("{\"sha256\":\"half\n{"), "{text}");
        assert!(text.ends_with('\n'));
        assert_eq!(pose::call_lines(&run, "R01").len(), 1);
        assert_eq!(pose::candidates(&run, "R01")[0].sha256, c.sha256);

        let refs = made_path(&run, "R01");
        fs::write(&refs, "{\"sha256\":").unwrap();
        let m = Made {
            sha256: "a".repeat(64),
            outline: "b".repeat(64),
            parts: vec!["sprite-1".into()],
            least: None,
            scale: 4,
            drawn: None,
            rotate: 0,
            gray: false,
            ratio: "auto_1k".into(),
            enlarge: false,
            lines: false,
            ground: None,
            figure_box: None,
            rules: None,
            gp: String::new(),
        };
        note_made(&run, "R01", &m).unwrap();
        let text = fs::read_to_string(&refs).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.starts_with("{\"sha256\":\n{"), "{text}");
        assert_eq!(read_made(&run, "R01"), [m]);
    }

    /// #276: a pose record a newer gp wrote is no pose of the check, and
    /// named, it is refused by its format line.
    #[test]
    fn a_pose_record_of_a_newer_format_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        run_of_two(&run);
        let f = pose::record_path(&run, "R02");
        let text = fs::read_to_string(&f).unwrap();
        let (_, body) = text.split_once('\n').unwrap();
        fs::write(&f, format!("format = \"gp-pose 9\"\n{body}")).unwrap();
        let (known, refused) = cells_of(&run);
        assert_eq!(known, ["R01"]);
        assert_eq!(refused.len(), 1);
        assert!(refused[0].1.contains("\"gp-pose 9\""), "{refused:?}");
        let lines = check(&plan(&run, &run, false), &stand_in).unwrap();
        assert!(lines.iter().all(|l| l.cell == "R01"), "{lines:?}");
        let mut named = plan(&run, &run, false);
        named.cells = vec!["R02".into()];
        let e = check(&named, &stand_in).unwrap_err().to_string();
        assert!(e.contains("\"gp-pose 9\""), "{e}");
    }

    #[test]
    fn a_pair_made_again_from_the_rom_is_equal_by_hash_and_nothing_is_written_without_write() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        let [a, b] = run_of_two(&run);
        let before = files(d.path());
        let p = plan(&run, &run, false);
        let lines = check(&p, &stand_in).unwrap();
        assert_eq!(lines.len(), 4);
        for l in &lines {
            assert_eq!(l.state, "equal", "{l:?}");
            assert!(!l.in_home && !l.written, "{l:?}");
            assert!(!l.how.as_ref().unwrap().recorded);
        }
        // Which values matched is said: the piece's own scale and no
        // padding for one, three times the size padded square for the other.
        let of = |cell: &str, tag: &str| {
            lines
                .iter()
                .find(|l| l.cell == cell && l.tag == tag)
                .unwrap()
        };
        let h = of("R01", "orig").how.clone().unwrap();
        assert_eq!((h.scale, h.ratio.as_str()), (4, "auto_1k"));
        assert_eq!(of("R01", "orig").made_size, Some([1024, 1024]));
        let h = of("R02", "orig").how.clone().unwrap();
        assert_eq!((h.scale, h.ratio.as_str()), (3, "1024:1024"));
        assert_eq!(of("R02", "orig").made_size, Some([960, 960]));
        assert_eq!(files(d.path()), before, "a check without --write wrote");
        let t = text(&lines, &p);
        assert!(
            t.contains("2 of 2 orig pictures made and equal, 0 different, 0 cannot be made; 0 in the home run"),
            "{t}"
        );
        assert!(
            t.ends_with("4 equal and missing in the home run; nothing was written: give --write\n"),
            "{t}"
        );

        // With --write each goes into the home run's kept folder under its
        // hash, with the bytes that have it, and nothing else is written.
        let lines = check(&plan(&run, &run, true), &stand_in).unwrap();
        assert!(lines.iter().all(|l| l.written && l.in_home), "{lines:?}");
        let mut after = files(d.path());
        for bytes in [&a.0, &a.1, &b.0, &b.1] {
            let f = run.join("kept").join(format!("{}.png", sha_of(bytes)));
            assert_eq!(after.remove(&f).as_ref(), Some(bytes));
        }
        assert_eq!(after, before);
        // A second --write finds them there and writes nothing.
        let lines = check(&plan(&run, &run, true), &stand_in).unwrap();
        assert!(lines.iter().all(|l| l.in_home && !l.written), "{lines:?}");
    }

    #[test]
    fn a_picture_that_differs_is_reported_with_both_hashes_and_refused_under_write() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        let [a, _] = run_of_two(&run);
        // R01's record names another picture as its orig.
        let other = "ab".repeat(32);
        record(&run, "R01", "auto_1k", &other, &sha_of(&a.1));
        let mut p = plan(&run, &run, true);
        p.cells = vec!["R01".into()];
        let before = files(d.path());
        let lines = check(&p, &stand_in).unwrap();
        let orig = &lines[0];
        assert_eq!(
            (orig.tag.as_str(), orig.state.as_str()),
            ("orig", "different")
        );
        assert_eq!(orig.sha256, other);
        assert_eq!(orig.made_sha256, sha_of(&a.0));
        assert_eq!(orig.made_size, Some([1024, 1024]));
        assert_eq!(orig.made_bytes, Some(a.0.len() as u64));
        assert!(orig.why.starts_with("refused"), "{}", orig.why);
        assert!(!orig.written && !orig.in_home);
        // The outline is still its record's, and is written; the picture
        // that differs is not, under either hash.
        assert_eq!(lines[1].state, "equal");
        assert!(lines[1].written);
        let mut after = files(d.path());
        let f = run.join("kept").join(format!("{}.png", sha_of(&a.1)));
        assert!(after.remove(&f).is_some());
        assert_eq!(after, before);
        let t = text(&lines, &p);
        assert!(
            t.contains(&format!(
                "made and different: made {} (1024 by 1024, {} bytes), recorded {other} (its size is not known: the home run does not have it); refused",
                sha_of(&a.0),
                a.0.len()
            )),
            "{t}"
        );
        // The recorded picture's size is said when the home run has it.
        fs::write(run.join("kept").join(format!("{other}.png")), &a.1).unwrap();
        let lines = check(&plan(&run, &run, false), &stand_in).unwrap();
        assert_eq!(lines[0].kept_size, Some([1024, 1024]));
        assert_eq!(lines[0].kept_bytes, Some(a.1.len() as u64));

        // Bytes are never kept under a hash they do not have.
        let e = put(&run, &other, &a.0).unwrap_err();
        assert!(e.starts_with("refused: the picture made has sha256"), "{e}");
        assert_eq!(
            fs::read(run.join("kept").join(format!("{other}.png"))).unwrap(),
            a.1
        );
    }

    #[test]
    fn what_cannot_be_made_says_why() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        run_of_two(&run);
        let sha = "cd".repeat(32);
        // A pose that is no cell of the sheets, and one with no sprite.
        record(&run, "R09", "auto_1k", &sha, &sha);
        record(&run, "T01", "auto_1k", &sha, &sha);
        let why = |lines: &[Line], cell: &str| {
            let l = lines.iter().find(|l| l.cell == cell).unwrap();
            assert_eq!(l.state, "cannot", "{l:?}");
            l.why.clone()
        };
        let lines = check(&plan(&run, &run, false), &stand_in).unwrap();
        assert!(
            why(&lines, "R09")
                .starts_with("no recorded parameters: R09 is no cell of the run's sheets"),
            "{lines:?}"
        );
        assert!(
            why(&lines, "T01").starts_with("no recorded parameters: T01 names no board sprite"),
            "{lines:?}"
        );
        // No ROM: the drawer's own words.
        let no_rom = |_: &Ask| -> Result<Rgba, String> {
            Err("no romset of the game is on this machine".into())
        };
        let lines = check(&plan(&run, &run, true), &no_rom).unwrap();
        assert_eq!(
            why(&lines, "R01"),
            "no romset of the game is on this machine"
        );
        assert!(!run.join("kept").exists());
        // No sheets at all.
        fs::remove_file(run.join("sheets/sheets.json")).unwrap();
        let lines = check(&plan(&run, &run, false), &stand_in).unwrap();
        assert!(
            why(&lines, "R01").starts_with("no recorded parameters: ")
                && why(&lines, "R01").contains("sheets.json is not there"),
            "{lines:?}"
        );
        let t = text(&lines, &plan(&run, &run, false));
        assert!(t.contains("R01 @orig"), "{t}");
        assert!(
            t.contains(": cannot be made: no recorded parameters"),
            "{t}"
        );
        // A pose asked for by a name no record has is an error.
        let mut p = plan(&run, &run, false);
        p.cells = vec!["Z99".into()];
        assert!(check(&p, &stand_in).is_err());
    }

    #[test]
    fn nothing_is_ever_written_under_a_themes_source_folder_or_a_repository() {
        let d = tempfile::tempdir().unwrap();
        // The records are a copy in a theme's source; the home is apart.
        let src = d.path().join("games/mosshop/themes/chalk-src/pose-run");
        let home_run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        let [a, b] = run_of_two(&src);
        let before = files(&d.path().join("games"));
        let lines = check(&plan(&src, &home_run, true), &stand_in).unwrap();
        assert!(lines.iter().all(|l| l.written), "{lines:?}");
        assert_eq!(files(&d.path().join("games")), before);
        let kept = files(&home_run);
        assert_eq!(kept.len(), 4);
        for bytes in [&a.0, &a.1, &b.0, &b.1] {
            assert!(kept.values().any(|v| v == bytes));
        }
        // A home run that is itself under a source folder is refused
        // before anything is drawn, and so is one inside a repository.
        let e = check(&plan(&src, &src, true), &stand_in).unwrap_err();
        assert!(
            format!("{e}").contains("under a theme's source folder (chalk-src)"),
            "{e}"
        );
        assert_eq!(files(&d.path().join("games")), before);
        let e = put(&src, &sha_of(&a.0), &a.0).unwrap_err();
        assert!(e.contains("under a theme's source folder"), "{e}");
        let repo = d.path().join("checkout");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let inside = repo.join("runs/chalk");
        let e = check(&plan(&src, &inside, true), &stand_in).unwrap_err();
        assert!(format!("{e}").contains("is inside the repository"), "{e}");
        let e = put(&inside, &sha_of(&a.0), &a.0).unwrap_err();
        assert!(e.contains("is inside the repository"), "{e}");
        assert!(!inside.exists());
        // Without --write a check of such a run is a read, and runs.
        let lines = check(&plan(&src, &src, false), &stand_in).unwrap();
        assert!(lines.iter().all(|l| l.state == "equal"));
        assert_eq!(files(&d.path().join("games")), before);
    }

    #[test]
    fn a_line_the_call_wrote_makes_the_pair_again_with_no_search() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(run.join("sheets/sheets.json"), SHEETS).unwrap();
        // A pair no search finds: drawn through cut rules the plan names
        // no theme for, turned, in gray, with a figure box.
        let rules = d.path().join("rules");
        fs::create_dir_all(rules.join("theme")).unwrap();
        let lines = vec!["#+ recolor sprite-baker-01 3=-".to_owned()];
        fs::write(rules.join("theme/art.txt"), lines.join("\n") + "\n").unwrap();
        let parts = ["sprite-baker-01@0,0".to_owned()];
        let raw = stand_in(&Ask {
            parts: &parts,
            least: None,
            scale: Some(3),
            sheet: None,
            rules: Some(&rules),
        })
        .unwrap();
        let sending = Sending {
            piece_k: 3,
            figure_box: Some([8, 8, 64, 100]),
            rotate: 90,
            gray: true,
            model: "seedream5.5",
            ratio: None,
            enlarge: true,
            lines: false,
            ground: None,
        };
        let sent = sent_pictures(&raw, &sending);
        let made = made_of(&sent, &sending, &parts, None, Some(lines), Some(3));
        assert_eq!(made.ratio, "auto_1k");
        assert_eq!(made.sha256, sha_of(&sent.piece.png()));
        record(&run, "R01", "auto_1k", &made.sha256, &made.outline);
        let found = check(&plan(&run, &run, false), &stand_in).unwrap();
        assert!(found.iter().all(|l| l.state == "different"), "{found:?}");
        // The line is written once for a pair, and the check reads it.
        note_made(&run, "R01", &made).unwrap();
        note_made(&run, "R01", &made).unwrap();
        assert_eq!(read_made(&run, "R01"), std::slice::from_ref(&made));
        let text_of_line = fs::read_to_string(made_path(&run, "R01")).unwrap();
        assert!(!text_of_line.contains(&d.path().display().to_string()));
        let found = check(&plan(&run, &run, false), &stand_in).unwrap();
        for l in &found {
            assert_eq!(l.state, "equal", "{l:?}");
            let h = l.how.as_ref().unwrap();
            assert!(h.recorded);
            assert_eq!((h.scale, h.rotate, h.gray), (3, 90, true));
            assert_eq!(h.rules, "recorded");
        }
        assert_eq!(
            found[1].how.as_ref().unwrap().figure_box,
            Some([8, 8, 64, 100])
        );
    }

    /// A line keeps the scale the piece was drawn at apart from the
    /// piece's width over its cell's: a piece whose parts reach past the
    /// cell's size is wider than the cell, so the two differ, and the
    /// pair is made again by drawing at the first and following the
    /// figure box by the second. A line with no drawn scale is drawn at
    /// the scale `gp theme look piece` chooses, as the call drew it.
    #[test]
    fn a_line_keeps_the_drawn_scale_apart_from_the_pieces_width_over_its_cells() {
        use crate::theme_generate::drawn_scale;
        assert_eq!(
            drawn_scale(
                "wrote /p/piece.png (96 by 64 pixels, 2 times the game's) from your romset; a picture\n"
            ),
            Some(2)
        );
        assert_eq!(drawn_scale("wrote nothing"), None);
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(run.join("sheets/sheets.json"), SHEETS).unwrap();
        // R01's cell is 32 wide. Its piece is drawn 48 wide in the game's
        // pixels at 2 times: 96 pixels, 3 to a pixel of the cell.
        let parts = ["sprite-baker-01@0,0".to_owned()];
        for drawn in [Some(2), None] {
            let ask = Ask {
                parts: &parts,
                least: Some([48, 32]),
                scale: drawn,
                sheet: None,
                rules: None,
            };
            let raw = stand_in(&ask).unwrap();
            let k = drawn.unwrap_or(4);
            assert_eq!(raw.width, 48 * k);
            let piece_k = piece_scale([32, 32], raw.width);
            assert_ne!(piece_k, k, "the two scales differ for this piece");
            let sending = Sending {
                piece_k,
                figure_box: Some([8, 8, 64, 100]),
                rotate: 0,
                gray: false,
                model: "seedream5.5",
                ratio: None,
                enlarge: true,
                lines: false,
                ground: None,
            };
            let sent = sent_pictures(&raw, &sending);
            let made = made_of(&sent, &sending, &parts, Some([48, 32]), None, drawn);
            assert_eq!((made.scale, made.drawn), (piece_k, drawn));
            let _ = fs::remove_file(made_path(&run, "R01"));
            record(&run, "R01", "auto_1k", &made.sha256, &made.outline);
            let mut r = pose::read(&run, "R01").unwrap();
            r.figure_box = Some([8, 8, 64, 100]);
            pose::write(&run, &r).unwrap();
            note_made(&run, "R01", &made).unwrap();
            // The line ends in one newline and reads back whole.
            let text = fs::read_to_string(made_path(&run, "R01")).unwrap();
            assert!(text.ends_with('\n') && text.lines().count() == 1);
            assert_eq!(text.contains("\"drawn\""), drawn.is_some());
            let found = check(&plan(&run, &run, false), &stand_in).unwrap();
            for l in &found {
                assert_eq!(l.state, "equal", "{drawn:?} {l:?}");
                assert!(l.how.as_ref().unwrap().recorded, "{drawn:?}");
            }
        }
    }

    /// A picture counts as in the home when the file there has its
    /// bytes: a file of the name with other bytes is not the picture,
    /// and --write puts the picture in its place. A `kept` that is a link
    /// into a repository is refused by the folder's real path, and a
    /// write leaves no file but the picture. A hash a person wrote that
    /// is no hex is cut for a line on a character's edge.
    #[test]
    fn a_kept_file_counts_by_its_bytes_and_a_linked_kept_folder_is_checked_by_its_real_path() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(&d.path().join("home"), "mosshop", "chalk");
        let [a, _] = run_of_two(&run);
        let sha = sha_of(&a.0);
        let kept = run.join("kept");
        fs::create_dir_all(&kept).unwrap();
        let file = kept.join(format!("{sha}.png"));
        fs::write(&file, b"not the picture").unwrap();
        let lines = check(&plan(&run, &run, false), &stand_in).unwrap();
        let orig = lines
            .iter()
            .find(|l| l.cell == "R01" && l.tag == "orig")
            .unwrap();
        assert!(orig.state == "equal" && !orig.in_home, "{orig:?}");
        let lines = check(&plan(&run, &run, true), &stand_in).unwrap();
        let orig = lines
            .iter()
            .find(|l| l.cell == "R01" && l.tag == "orig")
            .unwrap();
        assert!(orig.written && orig.in_home, "{orig:?}");
        assert_eq!(fs::read(&file).unwrap(), a.0);
        // Nothing but pictures named by their hash is left in kept/.
        for e in fs::read_dir(&kept).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            assert!(n.len() == 68 && n.ends_with(".png"), "{n}");
        }
        // kept/ a link into a checkout: the real folder is what is checked.
        #[cfg(unix)]
        {
            let repo = d.path().join("checkout");
            fs::create_dir_all(repo.join(".git")).unwrap();
            fs::create_dir_all(repo.join("pictures")).unwrap();
            let other = pose::run_dir(&d.path().join("home"), "mosshop", "ink");
            fs::create_dir_all(&other).unwrap();
            std::os::unix::fs::symlink(repo.join("pictures"), other.join("kept")).unwrap();
            let e = put(&other, &sha, &a.0).unwrap_err();
            assert!(e.contains("is inside the repository"), "{e}");
            assert_eq!(fs::read_dir(repo.join("pictures")).unwrap().count(), 0);
        }
        // A record's hash that is no hex, in a line.
        assert_eq!(pose::sha12("ééééééééééééééé"), "éééééééééééé");
        assert_eq!(pose::sha12("abc"), "abc");
        let odd = Line {
            cell: "R01".into(),
            tag: "orig".into(),
            sha256: "é".repeat(40),
            state: "cannot".into(),
            why: "no romset".into(),
            ..Line::default()
        };
        let t = text(&[odd], &plan(&run, &run, false));
        assert!(t.contains(&"é".repeat(12)), "{t}");
    }
}
