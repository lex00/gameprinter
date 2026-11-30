//! The pose editor's record (docs/mechanic-page.md, "The pose editor"):
//! for a theme whose figures `gp theme generate --enhance` makes from an
//! arcade game's own frames, each pose (a cell of the theme's sheet) keeps
//! in the run folder (`$GP_HOME/work/theme-runs/GAME/THEME`):
//!
//! - `poses/CELL.candidates.jsonl`: every result a call made for it, one
//!   line each (its sha256, round, model, credits, outline score, the
//!   prompt sent and the references' tags), its picture kept as
//!   `poses/CELL/SHA.png`, so a later round never overwrites one;
//! - `poses/CELL.toml`: the pose's record (its prompt, model, references,
//!   recipe, the picked candidate's sha256 and whether it is approved).
//!
//! An approved pose is locked: `gp theme generate` makes no call for it and
//! `gp theme fit --large` leaves its pictures as they are. gp serve's
//! `api/poses` routes and the MCP tools `pose_show` and `pose_approve` read
//! and write the same files.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Config, Reply};

/// How a picked candidate becomes the game's pictures, as settings gp
/// applies the same way every time. No brush and no hand cleanup: the
/// point is a picture made in one go.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// Where the figure goes: `height` is one even scale that makes it
    /// the original's height.
    pub placement: String,
    /// The figure's edge: `model` keeps the model's own.
    pub edge: String,
    /// Boxes of the figure the theme draws itself (its glass, its tap),
    /// cut out of the picture: `X,Y,W,H` in the game's pixels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
    /// The original's pens kept where a box is cut.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pens: Vec<u8>,
    /// Game pictures left out of the figure (a prop the theme draws).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leave_out: Vec<String>,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe {
            placement: "height".into(),
            edge: "model".into(),
            cut: Vec::new(),
            pens: Vec::new(),
            leave_out: Vec::new(),
        }
    }
}

/// A pose's record, `RUN/poses/CELL.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub cell: String,
    /// The whole prompt the pose's next call sends.
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub model: String,
    /// The references' tags (orig, outline, face).
    #[serde(default)]
    pub refs: Vec<String>,
    #[serde(default)]
    pub recipe: Recipe,
    /// The picked candidate's sha256.
    #[serde(default)]
    pub picked: String,
    #[serde(default)]
    pub approved: bool,
    /// The character the pose draws (`poses/characters/NAME.toml`), whose
    /// shared words its prompt is made of, with its own pose line after
    /// them (character-description-in-every-pose).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character: String,
    /// The pose's own words, the one part of a character's pose edited
    /// per pose.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pose_line: String,
}

/// What every pose of one character sends, kept once
/// (`RUN/poses/characters/NAME.toml`), so no pose describes the
/// character differently (owner 2026-11-29: a consistency pass that shared
/// only the template left the description in each pose's own words, and
/// one pose lost a detail of the face).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Character {
    #[serde(default)]
    pub name: String,
    /// The words every pose sends first; `{description}` where the
    /// description goes in them, else it goes after them.
    #[serde(default)]
    pub template: String,
    /// The one line that describes the character ("He is ...").
    #[serde(default)]
    pub description: String,
    /// The words each pose that sends `@look` sends after the shared part
    /// (every pose of the character but its look anchor).
    #[serde(default)]
    pub look_line: String,
    /// The pose whose picked result every other pose sends as `@look`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Whether the poses send `@outline` (unset: as the run does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<bool>,
}

impl Character {
    /// The template with the description in it.
    fn head(&self) -> String {
        let (t, d) = (self.template.trim(), self.description.trim());
        if t.contains("{description}") {
            t.replace("{description}", d)
        } else {
            [t, d]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    /// Whether pose `cell` sends the look anchor's result as `@look`.
    pub fn sends_look(&self, cell: &str) -> bool {
        self.look.as_deref().is_some_and(|l| l != cell)
    }

    /// The lines every pose `cell` of the character sends, in order.
    fn shared(&self, cell: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .head()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if self.sends_look(cell) && !self.look_line.trim().is_empty() {
            out.push(self.look_line.trim().to_owned());
        }
        out
    }

    /// The whole prompt pose `cell` sends: the shared part, then its pose
    /// line.
    pub fn prompt(&self, cell: &str, pose_line: &str) -> String {
        let mut lines = self.shared(cell);
        if !pose_line.trim().is_empty() {
            lines.push(pose_line.trim().to_owned());
        }
        lines.join("\n")
    }

    /// The first shared line `prompt` leaves out, when it leaves one out.
    pub fn dropped(&self, cell: &str, prompt: &str) -> Option<String> {
        self.shared(cell).into_iter().find(|l| !prompt.contains(l))
    }

    /// The pose line of a whole prompt that keeps the shared part: its
    /// lines that aren't shared.
    fn pose_line_of(&self, cell: &str, prompt: &str) -> String {
        let shared = self.shared(cell);
        prompt
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !shared.iter().any(|s| s == l))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn character_path(run: &Path, name: &str) -> PathBuf {
    poses(run)
        .join("characters")
        .join(format!("{}.toml", safe(name)))
}

/// The character's record, when it has one.
pub fn read_character(run: &Path, name: &str) -> Option<Character> {
    toml::from_str(&fs::read_to_string(character_path(run, name)).ok()?).ok()
}

/// Keeps the character's shared words: every pose of it sends them from
/// its next call on.
pub fn write_character(run: &Path, c: &Character) -> Result<(), String> {
    if c.name.trim().is_empty() {
        return Err("a character needs a name".into());
    }
    if c.description.trim().is_empty() {
        return Err(format!(
            "{}: an empty description leaves the character undescribed",
            c.name
        ));
    }
    let f = character_path(run, &c.name);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let text = toml::to_string(c).map_err(|e| e.to_string())?;
    fs::write(&f, text).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// The characters kept for the run, by name.
pub fn characters(run: &Path) -> Vec<Character> {
    let mut out: Vec<Character> = fs::read_dir(poses(run).join("characters"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| toml::from_str(&fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The pose's character, when its record names one that is kept.
pub fn character_of(run: &Path, cell: &str) -> Option<Character> {
    let r = read(run, cell)?;
    (!r.character.is_empty())
        .then(|| read_character(run, &r.character))
        .flatten()
}

/// The whole prompt the pose's next call sends: a character's pose made of
/// its character's shared words and its own pose line, any other its
/// record's prompt.
pub fn next_prompt(run: &Path, cell: &str) -> Option<String> {
    let r = read(run, cell)?;
    let p = match character_of(run, cell) {
        Some(c) => c.prompt(cell, &r.pose_line),
        None => r.prompt,
    };
    (!p.trim().is_empty()).then_some(p)
}

/// Makes the pose one of the character's, with `pose_line` its own words
/// (the pose editor's pose line). Refused for an approved pose, an unknown
/// character and an empty pose line.
pub fn set_pose_line(
    run: &Path,
    cell: &str,
    character: &str,
    pose_line: &str,
) -> Result<Record, String> {
    let c = read_character(run, character)
        .ok_or_else(|| format!("{cell}: no character {character} is kept"))?;
    if pose_line.trim().is_empty() {
        return Err(format!(
            "{cell}: an empty pose line says nothing of the pose"
        ));
    }
    let mut r = seeded(run, cell);
    if r.approved {
        return Err(format!(
            "{cell} is approved, so locked: no new call is made for it"
        ));
    }
    character.clone_into(&mut r.character);
    pose_line.trim().clone_into(&mut r.pose_line);
    r.prompt = c.prompt(cell, &r.pose_line);
    write(run, &r)?;
    Ok(r)
}

/// One result made for a pose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub sha256: String,
    /// 1 for the pose's first result, and one more for each after.
    pub round: u32,
    pub model: String,
    pub credits: u32,
    /// The share of the original's outline it keeps (0 to 1), when measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<f64>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub refs: Vec<String>,
    /// When it was made, in ms since the epoch.
    #[serde(default)]
    pub made_ms: u64,
}

/// A name safe as a file's: letters, digits, `.`, `-` and `_`, the rest
/// `_` (a cell's id as `gp theme generate` writes it).
pub fn safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A theme's run folder: `$GP_HOME/work/theme-runs/GAME/THEME`.
pub fn run_dir(home: &Path, game: &str, theme: &str) -> PathBuf {
    home.join("work")
        .join("theme-runs")
        .join(safe(game))
        .join(safe(theme))
}

fn poses(run: &Path) -> PathBuf {
    run.join("poses")
}

pub fn record_path(run: &Path, cell: &str) -> PathBuf {
    poses(run).join(format!("{}.toml", safe(cell)))
}

fn candidates_path(run: &Path, cell: &str) -> PathBuf {
    poses(run).join(format!("{}.candidates.jsonl", safe(cell)))
}

/// A candidate's picture.
pub fn picture(run: &Path, cell: &str, sha: &str) -> PathBuf {
    poses(run)
        .join(safe(cell))
        .join(format!("{}.png", safe(sha)))
}

/// The pose's record, when it has one.
pub fn read(run: &Path, cell: &str) -> Option<Record> {
    toml::from_str(&fs::read_to_string(record_path(run, cell)).ok()?).ok()
}

pub fn write(run: &Path, r: &Record) -> Result<(), String> {
    let f = record_path(run, &r.cell);
    fs::create_dir_all(poses(run)).map_err(|e| format!("{}: {e}", poses(run).display()))?;
    let text = toml::to_string(r).map_err(|e| e.to_string())?;
    fs::write(&f, text).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// Whether the pose is approved, so locked.
pub fn approved(run: &Path, cell: &str) -> bool {
    read(run, cell).is_some_and(|r| r.approved)
}

/// Every result made for the pose, oldest first.
pub fn candidates(run: &Path, cell: &str) -> Vec<Candidate> {
    fs::read_to_string(candidates_path(run, cell))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What a call sent for a pose, kept with its result.
pub struct Made<'a> {
    pub model: &'a str,
    pub credits: u32,
    pub outline: Option<f64>,
    pub prompt: &'a str,
    pub refs: Vec<String>,
}

/// Keeps a result made for the pose as a candidate: its picture as
/// `poses/CELL/SHA.png` and a line in its candidates. The same picture
/// kept again is the candidate it already is.
pub fn add_candidate(
    run: &Path,
    cell: &str,
    result: &Path,
    made: &Made,
) -> Result<Candidate, String> {
    let bytes = fs::read(result).map_err(|e| format!("reading {}: {e}", result.display()))?;
    let sha = {
        use sha2::Digest as _;
        sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let have = candidates(run, cell);
    if let Some(c) = have.iter().find(|c| c.sha256 == sha) {
        return Ok(c.clone());
    }
    let pic = picture(run, cell, &sha);
    if let Some(d) = pic.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&pic, &bytes).map_err(|e| format!("writing {}: {e}", pic.display()))?;
    let c = Candidate {
        sha256: sha,
        round: have.iter().map(|c| c.round).max().unwrap_or(0) + 1,
        model: made.model.to_owned(),
        credits: made.credits,
        outline: made.outline,
        prompt: made.prompt.to_owned(),
        refs: made.refs.clone(),
        made_ms: now_ms(),
    };
    let f = candidates_path(run, cell);
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
        .map_err(|e| format!("{}: {e}", f.display()))?;
    let line = serde_json::to_string(&c).map_err(|e| e.to_string())?;
    writeln!(out, "{line}").map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(c)
}

/// The pose as the panel shows it: its record, or one seeded from its
/// last candidate (the prompt its call sent, its model and references),
/// with every candidate.
pub fn show(run: &Path, cell: &str) -> Value {
    let cands = candidates(run, cell);
    let rec = read(run, cell).unwrap_or_else(|| {
        let last = cands.last();
        Record {
            cell: cell.to_owned(),
            prompt: last.map(|c| c.prompt.clone()).unwrap_or_default(),
            model: last.map(|c| c.model.clone()).unwrap_or_default(),
            refs: last.map(|c| c.refs.clone()).unwrap_or_default(),
            ..Record::default()
        }
    });
    let mut v = serde_json::to_value(&rec).unwrap_or(Value::Null);
    // A character's pose shows the prompt its next call sends, made of its
    // character's words now, and those words apart (shown, not edited, per
    // pose).
    if let Some(c) = character_of(run, cell) {
        v["prompt"] = json!(c.prompt(cell, &rec.pose_line));
        v["shared"] = json!(c.shared(cell).join("\n"));
        v["character_record"] = json!(c);
    }
    v["candidates"] = json!(cands);
    // The frame `gp theme generate --enhance` drew for it: its size in
    // game pixels and whether its 4x original is kept.
    let frame: Value = fs::read_to_string(frame_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    v["size"] = frame["size"].clone();
    v["original"] = json!(original_path(run, cell).is_file());
    v
}

/// `poses/CELL/frame.json`: the frame's size in game pixels and where its
/// result is pasted in the sheet, as `gp theme generate --enhance` wrote.
pub fn frame_path(run: &Path, cell: &str) -> PathBuf {
    poses(run).join(safe(cell)).join("frame.json")
}

/// `poses/CELL/original.png`: the original frame at 4 pixels a game pixel.
pub fn original_path(run: &Path, cell: &str) -> PathBuf {
    poses(run).join(safe(cell)).join("original.png")
}

/// Sets the whole prompt the pose's next call sends (the pose editor's
/// GENERATE), keeping the rest of its record (seeded from its last
/// candidate when it has none). Refused for an approved pose: it is locked.
/// A character's pose takes a prompt only when it keeps every shared line
/// of its character, word for word; the lines that aren't shared become its
/// pose line.
pub fn set_prompt(run: &Path, cell: &str, prompt: &str) -> Result<Record, String> {
    if prompt.trim().is_empty() {
        return Err(format!("{cell}: an empty prompt sends nothing to draw"));
    }
    let mut r = seeded(run, cell);
    if r.approved {
        return Err(format!(
            "{cell} is approved, so locked: no new call is made for it"
        ));
    }
    match character_of(run, cell) {
        Some(c) => {
            if let Some(l) = c.dropped(cell, prompt) {
                return Err(format!(
                    "{cell} is one of {}'s poses, and this prompt drops a line every one of them sends: \"{l}\". Change the pose line only, or the character's own words for all of them",
                    c.name
                ));
            }
            r.pose_line = c.pose_line_of(cell, prompt);
            r.prompt = c.prompt(cell, &r.pose_line);
        }
        None => prompt.clone_into(&mut r.prompt),
    }
    write(run, &r)?;
    Ok(r)
}

/// The pose's record, or one seeded from its last candidate's model and
/// references.
fn seeded(run: &Path, cell: &str) -> Record {
    read(run, cell).unwrap_or_else(|| {
        let last = candidates(run, cell).pop();
        Record {
            cell: cell.to_owned(),
            model: last.as_ref().map(|c| c.model.clone()).unwrap_or_default(),
            refs: last.map(|c| c.refs).unwrap_or_default(),
            ..Record::default()
        }
    })
}

/// Approves the pose with candidate `sha` (default: its last), locking
/// it: its record takes the candidate's prompt, model and references when
/// the record has none, the candidate as picked, and approved. Refused
/// when the pose has no such candidate.
pub fn approve(run: &Path, cell: &str, sha: Option<&str>) -> Result<Record, String> {
    let cands = candidates(run, cell);
    let c = match sha {
        Some(s) => cands.iter().find(|c| c.sha256 == s),
        None => cands.last(),
    }
    .ok_or_else(|| match sha {
        Some(s) => format!("{cell} has no candidate {s}"),
        None => format!("{cell} has no candidate to approve: make one first"),
    })?;
    let mut r = read(run, cell).unwrap_or_else(|| Record {
        cell: cell.to_owned(),
        ..Record::default()
    });
    if r.prompt.is_empty() {
        r.prompt.clone_from(&c.prompt);
    }
    if r.model.is_empty() {
        r.model.clone_from(&c.model);
    }
    if r.refs.is_empty() {
        r.refs.clone_from(&c.refs);
    }
    r.picked.clone_from(&c.sha256);
    r.approved = true;
    write(run, &r)?;
    Ok(r)
}

/// The cells of the run's sheets (`RUN/sheets/sheets.json`), each with
/// its slot and label, whether it is approved and how many candidates it
/// has.
pub fn list(run: &Path) -> Value {
    let sheets: Value = fs::read_to_string(run.join("sheets").join("sheets.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let mut out = Vec::new();
    for s in sheets["sheets"].as_array().into_iter().flatten() {
        for c in s["cells"].as_array().into_iter().flatten() {
            let Some(cell) = c["cell"].as_str() else {
                continue;
            };
            out.push(json!({
                "cell": cell,
                "slot": c["slot"],
                "label": c["label"],
                "pose": c["pose"],
                "sheet": s["id"],
                "approved": approved(run, cell),
                "candidates": candidates(run, cell).len(),
            }));
        }
    }
    json!({ "run": run, "poses": out })
}

/// `pose_show`'s and `pose_approve`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct PoseArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme, by its name (its run folder is
    /// $GP_HOME/work/theme-runs/GAME/THEME).
    pub theme: String,
    /// The pose: a cell of the theme's sheet (R01).
    pub cell: String,
    /// pose_approve: the candidate to approve, by its sha256 (default:
    /// the pose's last).
    #[serde(default)]
    pub sha256: Option<String>,
}

/// The MCP tool `pose_show`.
pub fn show_tool(config: &Config, a: PoseArgs) -> Result<Reply, String> {
    let run = run_dir(&config.home, &a.game, &a.theme);
    Ok(Reply::ok(show(&run, &a.cell)))
}

/// The MCP tool `pose_approve`.
pub fn approve_tool(config: &Config, a: PoseArgs) -> Result<Reply, String> {
    let run = run_dir(&config.home, &a.game, &a.theme);
    approve(&run, &a.cell, a.sha256.as_deref())?;
    Ok(Reply::ok(show(&run, &a.cell)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(prompt: &str) -> Made<'_> {
        Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.9),
            prompt,
            refs: vec!["orig".into(), "outline".into()],
        }
    }

    #[test]
    fn a_pose_keeps_each_result_and_approving_locks_it() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        let (a, b) = (d.path().join("a.png"), d.path().join("b.png"));
        fs::write(&a, b"first").unwrap();
        fs::write(&b, b"second").unwrap();
        let one = add_candidate(&run, "R01", &a, &made("draw him")).unwrap();
        // The same picture again is the same candidate.
        assert_eq!(
            add_candidate(&run, "R01", &a, &made("draw him")).unwrap(),
            one
        );
        let two = add_candidate(&run, "R01", &b, &made("draw him, apron white")).unwrap();
        assert_eq!((one.round, two.round), (1, 2));
        assert_eq!(
            fs::read(picture(&run, "R01", &one.sha256)).unwrap(),
            b"first"
        );
        // Before a record, the pose shows its last call's prompt.
        let v = show(&run, "R01");
        assert_eq!(v["prompt"], "draw him, apron white");
        assert_eq!(v["candidates"].as_array().unwrap().len(), 2);
        assert!(!approved(&run, "R01"));

        let r = approve(&run, "R01", Some(&one.sha256)).unwrap();
        assert!(r.approved && approved(&run, "R01"));
        assert_eq!(r.picked, one.sha256);
        assert_eq!(r.recipe, Recipe::default());
        let text = fs::read_to_string(record_path(&run, "R01")).unwrap();
        for k in [
            "prompt",
            "model",
            "refs",
            "recipe",
            "picked",
            "approved = true",
        ] {
            assert!(text.contains(k), "{k} in {text}");
        }
        assert_eq!(read(&run, "R01").unwrap(), r);
        assert!(approve(&run, "R01", Some("nope")).is_err());
        assert!(approve(&run, "R02", None).is_err());
        // Locked: no new prompt for it.
        assert!(set_prompt(&run, "R01", "draw him again").is_err());
    }

    #[test]
    fn a_prompt_set_for_a_pose_is_its_next_and_keeps_its_model() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        let a = d.path().join("a.png");
        fs::write(&a, b"first").unwrap();
        add_candidate(&run, "R01", &a, &made("draw him")).unwrap();
        let r = set_prompt(&run, "R01", "draw him, apron white").unwrap();
        assert_eq!(r.model, "seedream5.5");
        assert_eq!(show(&run, "R01")["prompt"], "draw him, apron white");
        assert!(!approved(&run, "R01"));
        assert!(set_prompt(&run, "R01", "  ").is_err());
        // The frame generate kept: its size, and the original's picture.
        fs::create_dir_all(original_path(&run, "R01").parent().unwrap()).unwrap();
        fs::write(frame_path(&run, "R01"), r#"{"size":[16,24]}"#).unwrap();
        fs::write(original_path(&run, "R01"), b"png").unwrap();
        let v = show(&run, "R01");
        assert_eq!(v["size"], json!([16, 24]));
        assert_eq!(v["original"], true);
    }

    #[test]
    fn the_list_is_the_run_sheets_cells() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[{"cell":"R01","slot":"entity.player","label":"run"},{"cell":"S01","slot":"entity.player"}]}]}"#,
        )
        .unwrap();
        let v = list(&run);
        let cells: Vec<&str> = v["poses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["cell"].as_str().unwrap())
            .collect();
        assert_eq!(cells, ["R01", "S01"]);
        assert_eq!(v["poses"][0]["approved"], false);
    }
}
