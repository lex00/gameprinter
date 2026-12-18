//! The pose editor's record (docs/mechanic-page.md, "The pose editor"):
//! for a theme whose figures `gp theme generate --enhance` makes from an
//! arcade game's own frames, each pose (a cell of the theme's sheet) keeps
//! in the run folder (`$GP_HOME/work/theme-runs/GAME/THEME`):
//!
//! - `poses/CELL.candidates.jsonl`: every result a call made for it, one
//!   line each (its sha256, round, model, credits, outline score, the
//!   prompt sent and the references' tags, and what else made it: the
//!   model's settings, each reference by its bytes' sha256 with what it
//!   was, the versions of the layers its prompt was composed from, the
//!   ledger's call and gp's version), its picture kept as
//!   `poses/CELL/SHA.png`, so a later round never overwrites one;
//! - `poses/CELL.toml`: the pose's record (its prompt, model, references,
//!   recipe, the picked candidate's sha256 and whether it is approved, and
//!   for an approved pose `[approved_recipe]`, all that made its picture).
//!
//! An approved pose's record may also keep the owner's decision that its
//! approved picture stays (`[kept]`, [`Decision`]; GitHub issue 101),
//! written by `gp theme pose keep` with what it was decided against, and
//! counted only while that is still so ([`standing`]).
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

use gp_theme::record_format::{self, Kind};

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
    /// The approved pose of the same character whose prompt this pose's was
    /// copied from, with only the pose sentence changed (GitHub issue 91:
    /// prompts written afresh for a character's later poses dropped and
    /// added sentences, and the pictures showed it).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copied_from: String,
    /// The sha256 of that approved prompt as it was copied, so a later
    /// change to it shows which poses are behind it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copied_sha256: String,
    /// The sha256 of the prompt the person set in the pose editor. While
    /// the pose's prompt is still that one, it is the person's own words
    /// and no worker's call is held to the approved prompt for it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person_sha256: String,
    /// When the pose was approved, in ms since the epoch (0 for one
    /// approved before this was kept): the newest approved pose of a
    /// character is the one a new pose's prompt starts from.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub approved_ms: u64,
    /// The prompt that made the approved picture: the picked candidate's
    /// own line, kept at APPROVE, so a later change to `prompt` never
    /// passes for the words the picture was made with (GitHub issue 95).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub approved_prompt: String,
    /// The references that call sent, by tag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approved_refs: Vec<String>,
    /// All that made the approved picture, kept at APPROVE from the picked
    /// candidate's line and the run as it stood (GitHub issue 114), so the
    /// pose can be made again later however its model, references and
    /// layers have changed since. `approved_prompt` and `approved_refs`
    /// stay for readers that know only those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_recipe: Option<ApprovedRecipe>,
    /// Where the pose's figure is in its original, `[x, y, w, h]` in the
    /// pixels of `poses/CELL/original.png`, leaving out what the game draws
    /// itself (an object above or beside the figure). With it the result's
    /// figure is fitted onto this box, `@outline` is cut from it and the
    /// outline score is measured inside it (GitHub issue 109). Without it
    /// the pose is placed as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
    /// The pose's own parts of a prompt composed from the theme's layers
    /// (`[layers]`; crate::layers): with them its next call sends the
    /// composed prompt, and `prompt` is only what it sent before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<crate::layers::PoseLayers>,
    /// An approved pose only: the decision that its approved picture
    /// stays as it is and is counted, not made again (`[kept]`, written
    /// by `gp theme pose keep`; GitHub issue 101).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Decision>,
    /// A pose whose approval the owner took off (`[unapproved]`, written
    /// by `gp theme pose unapprove`): who, when, why, and the picture whose
    /// approval it was. The rest of the record stays as the approval left
    /// it (`picked`, `approved_prompt`, `approved_recipe`, `[kept]`), so
    /// the picture and how it was made stay readable. The next approval
    /// clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unapproved: Option<TakenOff>,
    /// An approved pose only: each time the owner kept what is approved
    /// over rounds made after the approval (`[[turned_down]]`, written by
    /// `gp theme pending say --keep-approved` and the pending page's KEEP
    /// APPROVED). The rounds it names no longer wait for a verdict; a
    /// round made after it does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turned_down: Vec<TurnedDown>,
}

/// The owner's answer "keep what is approved" on a pose or an element
/// approved with rounds made since that nobody judged
/// ([`Record::turned_down`], and the element record's table of the same
/// name): who, where, when, the approved picture kept and the pictures
/// turned down. It approves nothing and changes no approval.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnedDown {
    /// Who decided, a word such as `owner`.
    pub by: String,
    /// Where they said it: `chat` (entered by the command), or `page`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub given: String,
    /// The day, `YYYY-MM-DD` (UTC).
    pub at: String,
    /// When, in ms since the epoch.
    pub at_ms: u64,
    /// The owner's words, when they gave any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The sha256 of the approved picture kept.
    pub kept: String,
    /// The sha256 of each picture turned down.
    pub pictures: Vec<String>,
}

/// Whether any of `list` turned down the picture `sha`.
pub fn is_turned_down(list: &[TurnedDown], sha: &str) -> bool {
    list.iter().any(|t| t.pictures.iter().any(|p| p == sha))
}

/// The owner's decision that a pose's approval is taken off
/// ([`Record::unapproved`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakenOff {
    /// Who decided, a word such as `owner`.
    pub by: String,
    /// Where they said it: `chat` (entered by the command), or `page`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub given: String,
    /// The day, `YYYY-MM-DD` (UTC).
    pub at: String,
    /// When, in ms since the epoch.
    pub at_ms: u64,
    /// Why, in the owner's words.
    pub why: String,
    /// The sha256 of the picture whose approval was taken off: the
    /// record's `picked` then, and still.
    pub picture: String,
    /// When that approval was made, in ms since the epoch (0 when it was
    /// not kept).
    #[serde(default)]
    pub approved_ms: u64,
}

/// Takes the approval off pose `cell`'s record, as the owner said
/// (`gp theme pose unapprove`): `approved` becomes false and
/// [`Record::unapproved`] says who, when, why and of which picture.
/// Nothing else of the record changes: the picked picture, the approved
/// prompt, references and recipe and the `[kept]` table stay, as the pose
/// editor's UNLOCK and `gp theme pose make --redo` leave them. Refused
/// with nothing written for a pose with no record, one that is not
/// approved, and an empty why. Without `write_it` nothing is written and
/// the record is what would be written.
pub fn unapprove(
    run: &Path,
    cell: &str,
    taken: TakenOff,
    write_it: bool,
) -> Result<Record, String> {
    if taken.why.trim().is_empty() {
        return Err(format!(
            "{cell}: the why is empty: say why the approval is taken off, in the owner's words"
        ));
    }
    let Some(mut r) = read(run, cell) else {
        return Err(format!(
            "{cell}: the run keeps no record of pose {cell} ({} is not there)",
            record_path(run, cell).display()
        ));
    };
    if !r.approved {
        return Err(match &r.unapproved {
            Some(u) => format!(
                "{cell} is not approved: its approval was taken off by {} on {}: {}",
                u.by, u.at, u.why
            ),
            None => format!("{cell} is not approved, so there is no approval to take off"),
        });
    }
    r.approved = false;
    r.unapproved = Some(TakenOff {
        why: taken.why.trim().to_owned(),
        picture: r.picked.clone(),
        approved_ms: match r.approved_ms {
            0 => r.approved_recipe.as_ref().map_or(0, |a| a.approved_ms),
            n => n,
        },
        ..taken
    });
    if write_it {
        write(run, &r)?;
    }
    Ok(r)
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// The decision that an approved pose's picture stays as it is (the owner
/// 2026-12-02, after looking at remakes old against new: for some poses
/// the approved picture stays). It says who decided, when and why, the
/// approved picture it is about, and what it was decided against: the
/// pose's look then with that pose's picked picture, and the words of the
/// prompt layers the pose's picture is made from as they were then. It
/// counts only while all of that is still so ([`standing`]), so a keep
/// never hides a later change: the pose approved with another picture,
/// its look's pose picking another picture, or a layer's words changing
/// each end it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Who decided, a word such as `owner`.
    pub by: String,
    /// The day of the decision, `YYYY-MM-DD`.
    pub at: String,
    /// Why, in words.
    pub why: String,
    /// The sha256 of the approved picture the decision is about: the
    /// record's `picked` then.
    pub picture: String,
    /// The pose the pose took its look from then ([`look_of`]); left out
    /// for a pose with none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// Each look pose then with the picture it had picked: `look`, and
    /// every pose the approved recipe names as a look it was sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<LookThen>,
    /// The shared prompt layers the pose's picture is made from, each by
    /// the sha256 of its words then (`none` for one the run did not
    /// hold): the layers the approved recipe names and the ones the pose
    /// composed its prompt from then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<crate::layers::LayerVersion>,
}

/// A look pose and the picture it had picked when a [`Decision`] was made
/// (empty when it had picked none).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookThen {
    pub pose: String,
    pub picked: String,
}

impl Decision {
    /// The decision in a line: `by owner on 2026-12-02: WHY`.
    pub fn words(&self) -> String {
        format!("by {} on {}: {}", self.by, self.at, self.why)
    }

    /// What it was decided against, in a line; empty when the pose had
    /// no look and no layer.
    pub fn against(&self) -> String {
        let short = |s: &str| sha12(s).to_owned();
        let mut parts: Vec<String> = self
            .looks
            .iter()
            .map(|l| {
                if l.picked.is_empty() {
                    format!("its look, pose {}, with no picked picture", l.pose)
                } else {
                    format!("its look, pose {} @ {}", l.pose, short(&l.picked))
                }
            })
            .collect();
        parts.extend(
            self.layers
                .iter()
                .map(|v| format!("layer {} {}", v.layer, short(&v.sha256))),
        );
        parts.join("; ")
    }
}

/// A pose's [`Decision`] with how it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub decision: Decision,
    /// Why it no longer counts, each a line; empty while it stands.
    pub fallen: Vec<String>,
    /// Whether it fell because the pose's approved picture is another one
    /// now (or the pose is not approved): then it is about a picture that
    /// is no longer the pose's, and `fallen` says only that.
    pub other_picture: bool,
}

impl Standing {
    pub fn stands(&self) -> bool {
        self.fallen.is_empty()
    }
}

/// What a decision on `r` made now would be made against: its look, each
/// look pose with its picked picture, and each layer with its words' hash.
fn against_now(
    run: &Path,
    r: &Record,
) -> (String, Vec<LookThen>, Vec<crate::layers::LayerVersion>) {
    let look = look_of(run, &r.cell).unwrap_or_default();
    let recipe = r.approved_recipe.as_ref();
    let mut poses: Vec<String> = Vec::new();
    poses.extend((!look.is_empty()).then(|| look.clone()));
    for x in recipe
        .and_then(|a| a.references.get())
        .into_iter()
        .flatten()
        .filter(|x| x.from == "look")
    {
        if !poses.contains(&x.pose) {
            poses.push(x.pose.clone());
        }
    }
    let looks = poses
        .into_iter()
        .map(|pose| LookThen {
            picked: read(run, &pose).map(|l| l.picked).unwrap_or_default(),
            pose,
        })
        .collect();
    let now = crate::layers::read(run);
    let mut keys: Vec<String> = recipe
        .and_then(|a| a.layers.get())
        .into_iter()
        .flatten()
        .map(|v| v.layer.clone())
        .collect();
    if let (Some(l), Some(p)) = (&now, &r.layers) {
        for v in crate::layers::versions(l, p, &r.refs) {
            if !keys.contains(&v.layer) {
                keys.push(v.layer);
            }
        }
    }
    let layers = keys
        .into_iter()
        .map(|layer| crate::layers::LayerVersion {
            sha256: layer_now(now.as_ref(), &layer),
            layer,
        })
        .collect();
    (look, looks, layers)
}

/// The sha256 of a layer's words as the run holds them now, or [`NONE`].
fn layer_now(now: Option<&crate::layers::Layers>, key: &str) -> String {
    now.and_then(|l| crate::layers::text_of(l, key))
        .map_or_else(|| NONE.to_owned(), |t| sha_of(t.trim()))
}

/// The decision pose record `r` keeps, with how it stands against the run
/// now; None for a record with none. It stands while the pose is approved
/// with the picture it names, the pose takes its look from the pose it
/// names, each look pose it names has the picked picture it names, and
/// each layer it names has the words it names. Anything else is a line of
/// `fallen`, which says what the decision was made against and what is
/// there now.
pub fn standing(run: &Path, r: &Record) -> Option<Standing> {
    let d = r.kept.clone()?;
    let short = |s: &str| {
        if s.is_empty() {
            NONE.to_owned()
        } else {
            sha12(s).to_owned()
        }
    };
    let mut fallen = Vec::new();
    if !r.approved {
        fallen.push(format!(
            "it was made about the approved picture {}, and the pose is not approved now",
            short(&d.picture)
        ));
    } else if r.picked != d.picture {
        fallen.push(format!(
            "it was made about the approved picture {}, and the pose's approved picture is now {}",
            short(&d.picture),
            short(&r.picked)
        ));
    }
    if !fallen.is_empty() {
        return Some(Standing {
            decision: d,
            fallen,
            other_picture: true,
        });
    }
    let look = look_of(run, &r.cell).unwrap_or_default();
    let pose_or_none = |p: &str| {
        if p.is_empty() {
            "no pose".to_owned()
        } else {
            format!("pose {p}")
        }
    };
    if look != d.look {
        fallen.push(format!(
            "its look is now {}: the decision was made when it was {}",
            pose_or_none(&look),
            pose_or_none(&d.look)
        ));
    }
    for l in &d.looks {
        let now = read(run, &l.pose).map(|x| x.picked).unwrap_or_default();
        if now != l.picked {
            fallen.push(format!(
                "its look, pose {}, has another picked picture than when the decision was made: the decision names {}, now {}",
                l.pose,
                short(&l.picked),
                short(&now)
            ));
        }
    }
    let layers = crate::layers::read(run);
    for v in &d.layers {
        let now = layer_now(layers.as_ref(), &v.layer);
        if now != v.sha256 {
            fallen.push(format!(
                "layer {} changed since the decision was made: the decision names the words {}, now {}",
                v.layer,
                short(&v.sha256),
                short(&now)
            ));
        }
    }
    Some(Standing {
        decision: d,
        fallen,
        other_picture: false,
    })
}

/// One pose of `gp theme pose keep`: its cell, the decision written (or
/// taken back), and the decision it replaced, when one that no longer
/// stood was there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Keeping {
    pub cell: String,
    pub kept: Decision,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<Decision>,
}

/// Each cell of `cells` once, a second naming refused.
fn once(cells: &[String], refused: &mut Vec<(String, String)>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for c in cells {
        if seen.contains(c) {
            refused.push((c.clone(), "it is named twice".to_owned()));
        } else {
            seen.push(c.clone());
        }
    }
    seen
}

/// Writes the decision that each of `cells`' approved pictures stays
/// (`gp theme pose keep`): who (`by`), the day (`at`, YYYY-MM-DD) and
/// `why`, with the pose's approved picture and what the decision is made
/// against now ([`Decision`]). Every pose is checked before any record is
/// written: Err lists each refused cell with why, and then nothing was
/// written. Refused: a cell named twice, a pose with no record, one that
/// is not approved, and one whose decision already stands. A decision
/// that no longer stands is replaced. Without `write_it` nothing is
/// written and the decisions are what would be.
pub fn keep(
    run: &Path,
    cells: &[String],
    by: &str,
    at: &str,
    why: &str,
    write_it: bool,
) -> Result<Vec<Keeping>, Vec<(String, String)>> {
    let mut refused: Vec<(String, String)> = Vec::new();
    let all = |why: String| Err(vec![(String::new(), why)]);
    if by.trim().is_empty() {
        return all("who decided is empty: a word such as \"owner\"".to_owned());
    }
    if !crate::element::date_ok(at) {
        return all(format!("the day is {at:?}, not a day as YYYY-MM-DD"));
    }
    if why.trim().is_empty() {
        return all("the why is empty: why the approved picture stays, in words".to_owned());
    }
    if cells.is_empty() {
        return all("no pose is named".to_owned());
    }
    let mut out: Vec<(Record, Keeping)> = Vec::new();
    for cell in once(cells, &mut refused) {
        let Some(mut r) = read(run, &cell) else {
            refused.push((
                cell.clone(),
                format!(
                    "the run keeps no record of pose {cell} ({} is not there)",
                    record_path(run, &cell).display()
                ),
            ));
            continue;
        };
        if !r.approved || r.picked.is_empty() {
            refused.push((
                cell,
                "it is not approved: only an approved pose's picture is kept as approved (APPROVE it first)"
                    .to_owned(),
            ));
            continue;
        }
        let was = standing(run, &r);
        if let Some(s) = was.as_ref().filter(|s| s.stands()) {
            refused.push((
                cell,
                format!(
                    "it is kept as approved already, {}; --remove takes that decision back",
                    s.decision.words()
                ),
            ));
            continue;
        }
        let (look, looks, layers) = against_now(run, &r);
        let d = Decision {
            by: by.trim().to_owned(),
            at: at.to_owned(),
            why: why.trim().to_owned(),
            picture: r.picked.clone(),
            look,
            looks,
            layers,
        };
        r.kept = Some(d.clone());
        out.push((
            r,
            Keeping {
                cell,
                kept: d,
                replaced: was.map(|s| s.decision),
            },
        ));
    }
    if !refused.is_empty() {
        return Err(refused);
    }
    if write_it {
        for (r, _) in &out {
            write(run, r).map_err(|e| vec![(r.cell.clone(), e)])?;
        }
    }
    Ok(out.into_iter().map(|(_, k)| k).collect())
}

/// Takes the decision back from each of `cells`' records (`gp theme pose
/// keep --remove`), standing or not; every other field of a record stays.
/// All are checked before any is written: Err lists each refused cell (a
/// cell named twice, no record, no decision). Without `write_it` nothing
/// is written.
pub fn unkeep(
    run: &Path,
    cells: &[String],
    write_it: bool,
) -> Result<Vec<Keeping>, Vec<(String, String)>> {
    let mut refused: Vec<(String, String)> = Vec::new();
    if cells.is_empty() {
        return Err(vec![(String::new(), "no pose is named".to_owned())]);
    }
    let mut out: Vec<(Record, Keeping)> = Vec::new();
    for cell in once(cells, &mut refused) {
        let Some(mut r) = read(run, &cell) else {
            refused.push((
                cell.clone(),
                format!("the run keeps no record of pose {cell}"),
            ));
            continue;
        };
        let Some(d) = r.kept.take() else {
            refused.push((cell, "its record keeps no decision to take back".to_owned()));
            continue;
        };
        out.push((
            r,
            Keeping {
                cell,
                kept: d,
                replaced: None,
            },
        ));
    }
    if !refused.is_empty() {
        return Err(refused);
    }
    if write_it {
        for (r, _) in &out {
            write(run, r).map_err(|e| vec![(r.cell.clone(), e)])?;
        }
    }
    Ok(out.into_iter().map(|(_, k)| k).collect())
}

/// The word a recipe keeps for what nothing recorded.
pub const UNKNOWN: &str = "unknown";

/// The word a recipe keeps where there was none (no figure box, no layers).
pub const NONE: &str = "none";

/// gp's version, as a candidate's line and an approved recipe keep it.
pub const GP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A field of an approved recipe: its value, or a word saying why there is
/// none ([`UNKNOWN`] for a candidate made before the value was kept,
/// [`NONE`] where the pose had none). Never left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Kept<T> {
    Is(T),
    Not(String),
}

impl<T> Kept<T> {
    pub fn unknown() -> Self {
        Kept::Not(UNKNOWN.to_owned())
    }

    pub fn none() -> Self {
        Kept::Not(NONE.to_owned())
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Kept::Not(w) if w == UNKNOWN)
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Kept::Is(v) => Some(v),
            Kept::Not(_) => None,
        }
    }
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept::unknown()
    }
}

/// One reference a call sent, by its content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentRef {
    pub tag: String,
    /// The sha256 of the bytes sent; the run keeps them as `kept/SHA.png`.
    pub sha256: String,
    /// What it was: `orig` (the original's own frame), `outline` (cut from
    /// that frame; `figure_box` the box it was cut from, when the pose had
    /// one), `look` (pose `pose`'s candidate `candidate`), `own` (the
    /// pose's own earlier candidate `candidate`), `pose` (pose `pose`'s
    /// original), `file` (`file`, below the run folder: `refs/NAME.png`),
    /// `outside` (a picture of the run's options kept elsewhere, `file` its
    /// name) or `unknown`.
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pose: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub candidate: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
}

impl SentRef {
    /// Whether the picture is the original's own art or made from it (its
    /// frame, its outline, another pose's original, a file the editor
    /// wrote from one): such a picture is named by its hash only and never
    /// goes into a repo.
    pub fn of_the_original(&self) -> bool {
        matches!(self.from.as_str(), "orig" | "outline" | "pose")
            || (self.from == "file" && !self.file.starts_with("refs/"))
    }

    /// The reference in a line's words.
    pub fn words(&self) -> String {
        let short = |s: &str| sha12(s).to_owned();
        let what = match self.from.as_str() {
            "orig" => "the original's frame".to_owned(),
            "outline" => match self.figure_box {
                Some([x, y, w, h]) => {
                    format!("the outline cut from the original, figure box {x},{y} {w} by {h}")
                }
                None => "the outline cut from the original".to_owned(),
            },
            "look" => format!("pose {} @ {}", self.pose, short(&self.candidate)),
            "own" => format!("its own earlier candidate {}", short(&self.candidate)),
            "pose" => format!("pose {}'s original", self.pose),
            "file" => self.file.clone(),
            "outside" => format!("{}, kept outside the run", self.file),
            other => other.to_owned(),
        };
        format!("@{}: {what} (sha256 {})", self.tag, short(&self.sha256))
    }
}

/// What a sent reference was, read from its tag and the file it was sent
/// from: `file` under the run folder `run`, for a call of pose `cell`.
/// `figure_box` is the pose's figure box when the call was made, kept with
/// its outline.
pub fn sent_ref(
    run: &Path,
    cell: &str,
    tag: &str,
    file: &Path,
    sha256: &str,
    figure_box: Option<[u32; 4]>,
) -> SentRef {
    let mut r = SentRef {
        tag: tag.to_owned(),
        sha256: sha256.to_owned(),
        from: UNKNOWN.to_owned(),
        ..SentRef::default()
    };
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let rel = whole(file)
        .strip_prefix(whole(run))
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"));
    // A candidate's picture, `poses/CELL/SHA.png`: a look, or the pose's own.
    let candidate = rel.as_deref().and_then(|p| {
        let mut parts = p.split('/');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some("poses"), Some(c), Some(f), None) => {
                let sha = f.strip_suffix(".png")?;
                (sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| (c.to_owned(), sha.to_owned()))
            }
            _ => None,
        }
    });
    match (tag, candidate, rel) {
        ("orig", _, _) => r.from = "orig".into(),
        ("outline", _, _) => {
            r.from = "outline".into();
            r.figure_box = figure_box;
        }
        (_, Some((c, sha)), _) => {
            r.from = if tag == "own" || c == safe(cell) {
                "own".into()
            } else {
                "look".into()
            };
            // The pose by its cell's own name, where a record has it.
            r.pose = cells_of(run)
                .into_iter()
                .find(|x| safe(x) == c)
                .unwrap_or(c);
            r.candidate = sha;
        }
        (t, _, _) if t.starts_with("pose_") => {
            r.from = "pose".into();
            r.pose = t["pose_".len()..].to_owned();
        }
        (_, _, Some(rel)) => {
            r.from = "file".into();
            r.file = rel;
        }
        (_, _, None) => {
            r.from = "outside".into();
            r.file = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
    }
    r
}

/// Where an approved picture was pasted into its sheet and how it was
/// fitted there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    /// The cell's part of the sheet's grid the result went into.
    pub rect: [u32; 4],
    /// Where the result's figure was fitted, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_to: Option<[u32; 4]>,
    /// Whether `fit_to` was the pose's own figure box.
    #[serde(default, skip_serializing_if = "is_false")]
    pub figure: bool,
    /// The record's placement rule ([`Recipe::placement`]).
    #[serde(default)]
    pub placement: String,
}

/// All that made an approved picture (`[approved_recipe]` in the pose's
/// record; GitHub issue 114). A field nothing recorded says `unknown`: a
/// candidate made before its line kept the value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ApprovedRecipe {
    /// The approved candidate's sha256.
    pub candidate: String,
    pub model: String,
    pub prompt: String,
    /// The paid call in the run's `ledger.jsonl`, by its key.
    pub call: String,
    /// The service's task for that call.
    pub task: String,
    /// gp's version when the candidate was made.
    pub gp: String,
    /// When the candidate was made and when it was approved, in ms since
    /// the epoch.
    pub made_ms: Kept<u64>,
    pub approved_ms: u64,
    /// The share of the original's outline the picture keeps.
    pub outline: Kept<f64>,
    /// The pose's figure box when it was approved.
    pub figure_box: Kept<[u32; 4]>,
    /// What the model was sent besides the prompt and the references: its
    /// ratio, quality and background, and the result's size.
    pub settings: Kept<std::collections::BTreeMap<String, String>>,
    pub paste: Kept<Placed>,
    /// Each reference sent, by content.
    pub references: Kept<Vec<SentRef>>,
    /// The shared layers the prompt was composed from, by version; `none`
    /// for a whole prompt.
    pub layers: Kept<Vec<crate::layers::LayerVersion>>,
    /// The pose's own parts then; `none` for a whole prompt.
    pub own: Kept<crate::layers::PoseLayers>,
}

impl ApprovedRecipe {
    /// The fields that say `unknown`, by name.
    pub fn unknown(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let word = |s: &str| s == UNKNOWN || s.is_empty();
        if word(&self.model) {
            out.push("model");
        }
        if word(&self.prompt) {
            out.push("prompt");
        }
        if self.settings.is_unknown() {
            out.push("settings");
        }
        if self.references.is_unknown() {
            out.push("references");
        }
        if self.layers.is_unknown() {
            out.push("layers");
        }
        if self.own.is_unknown() {
            out.push("own");
        }
        if self.figure_box.is_unknown() {
            out.push("figure_box");
        }
        if self.paste.is_unknown() {
            out.push("paste");
        }
        if self.outline.is_unknown() {
            out.push("outline");
        }
        if word(&self.call) {
            out.push("call");
        }
        if word(&self.task) {
            out.push("task");
        }
        if word(&self.gp) {
            out.push("gp");
        }
        if self.made_ms.is_unknown() {
            out.push("made_ms");
        }
        out
    }

    /// Takes from `other`, a recipe of the same approved picture kept in
    /// another place, each field this one says `unknown` and that one
    /// knows: the names of the fields taken. A field this recipe knows is
    /// never changed, so nothing known is lost to `unknown` (GitHub issue
    /// 129: the home's record can know more than the source's).
    pub fn take_known(&mut self, other: &Self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let word = |s: &str| s == UNKNOWN || s.is_empty();
        for (name, mine, theirs) in [
            ("model", &mut self.model, &other.model),
            ("prompt", &mut self.prompt, &other.prompt),
            ("call", &mut self.call, &other.call),
            ("task", &mut self.task, &other.task),
            ("gp", &mut self.gp, &other.gp),
        ] {
            if word(mine) && !word(theirs) {
                mine.clone_from(theirs);
                out.push(name);
            }
        }
        macro_rules! kept {
            ($name:literal, $field:ident) => {
                if self.$field.is_unknown() && !other.$field.is_unknown() {
                    self.$field.clone_from(&other.$field);
                    out.push($name);
                }
            };
        }
        kept!("settings", settings);
        kept!("references", references);
        kept!("layers", layers);
        kept!("own", own);
        kept!("figure_box", figure_box);
        kept!("paste", paste);
        kept!("outline", outline);
        kept!("made_ms", made_ms);
        out
    }

    /// The line the page shows under an approved pose.
    pub fn line(&self) -> String {
        match &self.references {
            Kept::Is(r) => format!(
                "made with {}, {} reference{}",
                self.model,
                r.len(),
                if r.len() == 1 { "" } else { "s" }
            ),
            Kept::Not(_) => format!("made with {}, references unknown", self.model),
        }
    }

    /// The recipe as read-only text (`gp theme pose show`, and the page).
    pub fn text(&self) -> String {
        fn word<T>(k: &Kept<T>, f: impl Fn(&T) -> String) -> String {
            match k {
                Kept::Is(v) => f(v),
                Kept::Not(w) => w.clone(),
            }
        }
        let boxed = |b: &[u32; 4]| format!("{},{} {} by {}", b[0], b[1], b[2], b[3]);
        let mut t = format!(
            "candidate: {}\nmodel: {}\nsettings: {}\ncall: {}\ntask: {}\ngp: {}\nmade: {}\napproved: {} ms\noutline: {}\nfigure box: {}\npaste: {}\n",
            self.candidate,
            self.model,
            word(&self.settings, |s| {
                if s.is_empty() {
                    NONE.to_owned()
                } else {
                    s.iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }),
            self.call,
            self.task,
            self.gp,
            word(&self.made_ms, |m| format!("{m} ms")),
            self.approved_ms,
            word(&self.outline, |o| format!("{:.0}%", o * 100.0)),
            word(&self.figure_box, boxed),
            word(&self.paste, |p| format!(
                "into {}, {}, placement {}",
                boxed(&p.rect),
                match &p.fit_to {
                    Some(f) => format!(
                        "its figure fitted to {}{}",
                        boxed(f),
                        if p.figure {
                            " (the pose's figure box)"
                        } else {
                            ""
                        }
                    ),
                    None => "not fitted".to_owned(),
                },
                p.placement
            )),
        );
        t.push_str("references:");
        match &self.references {
            Kept::Is(r) => {
                for x in r {
                    t.push_str(&format!("\n  {}", x.words()));
                }
                t.push('\n');
            }
            Kept::Not(w) => t.push_str(&format!(" {w}\n")),
        }
        t.push_str("layers:");
        match &self.layers {
            Kept::Is(l) => {
                for v in l {
                    t.push_str(&format!("\n  {} {}", v.layer, v.sha256));
                }
                t.push('\n');
            }
            Kept::Not(w) => t.push_str(&format!(" {w}\n")),
        }
        t.push_str("the pose's own parts:");
        match &self.own {
            Kept::Is(p) => {
                let mut say = |k: &str, v: &str| {
                    if !v.is_empty() {
                        t.push_str(&format!("\n  {k}: {v}"));
                    }
                };
                say("scene", &p.scene);
                say("character", &p.character);
                say("pose", &p.pose);
                say("extra", &p.extra);
                say("game_draws", &p.game_draws);
                say("off", &p.off.join(", "));
                for (s, w) in &p.replace {
                    say(&format!("its own {s}"), w);
                }
                t.push('\n');
            }
            Kept::Not(w) => t.push_str(&format!(" {w}\n")),
        }
        t.push_str(&format!("prompt:\n{}\n", self.prompt));
        t
    }
}

/// How the one sentence of a prompt that is the pose's own begins, as `gp
/// theme generate --enhance` writes it ("Pose and expression, as in @orig:
/// ..."). Every other sentence of a character's prompt is the same in all
/// its poses.
pub const POSE_SLOT: &str = "Pose and expression";

/// Where each sentence of `text` is, as byte ranges without the space
/// around them. A sentence ends at a full stop, `!` or `?` that space or
/// the text's end follows (a closing quote or bracket after it is the
/// sentence's), and at a line's end.
pub fn sentence_spans(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c == '\n' {
            if let Some(s) = start.take() {
                out.push((s, text[..i].trim_end().len()));
            }
            continue;
        }
        if start.is_none() {
            if c.is_whitespace() {
                continue;
            }
            start = Some(i);
        }
        if matches!(c, '.' | '!' | '?') {
            let mut end = i + c.len_utf8();
            while let Some(&(j, q)) = it.peek() {
                if matches!(q, '"' | '\'' | ')' | ']') {
                    end = j + q.len_utf8();
                    it.next();
                } else {
                    break;
                }
            }
            if it.peek().is_none_or(|&(_, n)| n.is_whitespace())
                && let Some(s) = start.take()
            {
                out.push((s, end));
            }
        }
    }
    if let Some(s) = start {
        out.push((s, text.trim_end().len()));
    }
    out.retain(|(a, b)| b > a);
    out
}

/// The sentences of `text`, in order.
pub fn sentences(text: &str) -> Vec<&str> {
    sentence_spans(text)
        .into_iter()
        .map(|(a, b)| &text[a..b])
        .collect()
}

/// A sentence with each run of space as one, so the same words on another
/// line or with two spaces between them are the same sentence.
fn plain(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_pose_sentence(s: &str) -> bool {
    s.trim_start().starts_with(POSE_SLOT)
}

/// The prompt's pose sentence: its first that begins [`POSE_SLOT`].
pub fn pose_sentence(prompt: &str) -> Option<&str> {
    sentences(prompt).into_iter().find(|s| is_pose_sentence(s))
}

/// `text` without the sentences at `spans` (in order), each taken out with
/// the space after it, so the sentences either side stay apart as they were.
fn cut_spans(text: &str, spans: &[(usize, usize)]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for &(a, b) in spans {
        out.push_str(&text[at..a]);
        let rest = &text[b..];
        at = b + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
        // A sentence alone on its line takes the line with it.
        if (out.is_empty() || out.ends_with('\n')) && text[at..].starts_with('\n') {
            at += 1;
        }
    }
    out.push_str(&text[at..]);
    out.trim().to_owned()
}

/// The approved prompt with its pose sentence changed to `pose` (a whole
/// sentence), every other word as it is: where a new pose of the character
/// starts. With no `pose` the pose sentence is taken out, since the
/// approved pose's own would describe the wrong pose; an approved prompt
/// with no pose sentence gets `pose` at its end.
pub fn with_pose_sentence(approved: &str, pose: Option<&str>) -> String {
    let slot = sentence_spans(approved)
        .into_iter()
        .find(|&(a, b)| is_pose_sentence(&approved[a..b]));
    match (slot, pose.map(str::trim).filter(|p| !p.is_empty())) {
        (Some((a, b)), Some(p)) => format!("{}{p}{}", &approved[..a], &approved[b..]),
        (Some(s), None) => cut_spans(approved, &[s]),
        (None, Some(p)) => format!("{} {p}", approved.trim_end()),
        (None, None) => approved.to_owned(),
    }
}

/// The sentences by which `prompt` differs from `approved` outside the
/// pose sentence: those it adds and those it drops, in the prompt's and
/// the approved prompt's order. Only each prompt's first pose sentence is
/// the slot, so a second one is an added sentence; where neither prompt
/// has a pose sentence, one sentence changed for one other is taken as it.
/// Both empty: the prompt is the approved one with at most its pose
/// sentence changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outside {
    pub added: Vec<String>,
    pub dropped: Vec<String>,
}

impl Outside {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.dropped.is_empty()
    }

    /// A line for each sentence, as a refusal lists them.
    pub fn lines(&self) -> Vec<String> {
        self.added
            .iter()
            .map(|s| format!("added: \"{s}\""))
            .chain(self.dropped.iter().map(|s| format!("dropped: \"{s}\"")))
            .collect()
    }
}

pub fn outside_slot(approved: &str, prompt: &str) -> Outside {
    let rest = |text: &str| -> Vec<String> {
        let mut slot = false;
        sentences(text)
            .into_iter()
            .filter(|s| {
                let first = is_pose_sentence(s) && !slot;
                slot |= first;
                !first
            })
            .map(plain)
            .collect()
    };
    let out = sentence_diff(&rest(approved), &rest(prompt));
    // Where neither marks its pose sentence (a game's own template with the
    // pose's words inside a sentence of its own), one sentence changed for
    // one other is the pose sentence.
    if pose_sentence(approved).is_none()
        && pose_sentence(prompt).is_none()
        && out.added.len() == 1
        && out.dropped.len() == 1
    {
        return Outside::default();
    }
    out
}

/// The sentences `b` adds to `a` and those it drops, each list in its own
/// side's order: what is left of each outside the longest run of sentences
/// both keep in order.
fn sentence_diff(a: &[String], b: &[String]) -> Outside {
    let mut l = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            l[i][j] = if a[i] == b[j] {
                l[i + 1][j + 1] + 1
            } else {
                l[i + 1][j].max(l[i][j + 1])
            };
        }
    }
    let mut out = Outside::default();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if l[i + 1][j] >= l[i][j + 1] {
            out.dropped.push(a[i].clone());
            i += 1;
        } else {
            out.added.push(b[j].clone());
            j += 1;
        }
    }
    out.dropped.extend(a[i..].iter().cloned());
    out.added.extend(b[j..].iter().cloned());
    out
}

/// The sentences `now` adds to `was` and those it drops, every sentence
/// counted (the pose sentence too), runs of space as one.
pub fn changed_sentences(was: &str, now: &str) -> Outside {
    let all = |t: &str| sentences(t).into_iter().map(plain).collect::<Vec<_>>();
    sentence_diff(&all(was), &all(now))
}

fn tag_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `text` names the reference `@tag` (and not a longer tag that
/// starts with it).
pub fn names_tag(text: &str, tag: &str) -> bool {
    let at = format!("@{tag}");
    text.match_indices(&at)
        .any(|(i, _)| !text[i + at.len()..].starts_with(tag_char))
}

/// The references a prompt names, each `@tag` once, in order.
pub fn tags_named(prompt: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, _) in prompt.match_indices('@') {
        // An address (name@place) is no tag.
        if prompt[..i].chars().next_back().is_some_and(tag_char) {
            continue;
        }
        let tag: String = prompt[i + 1..]
            .chars()
            .take_while(|c| tag_char(*c))
            .collect();
        if tag.starts_with(|c: char| c.is_ascii_alphabetic()) && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// The references `prompt` names that the pose's call doesn't send
/// (`sent`: the tags it sends): a sentence left behind when its reference
/// was taken off asks the model for a picture it never gets.
pub fn dangling(prompt: &str, sent: &[String]) -> Vec<String> {
    tags_named(prompt)
        .into_iter()
        .filter(|t| !sent.contains(t))
        .collect()
}

/// `prompt` without each sentence that names `@tag`, and the sentences
/// taken out. A sentence is the text from the end of the one before it to
/// its own end ([`sentence_spans`]).
pub fn without_tag(prompt: &str, tag: &str) -> (String, Vec<String>) {
    let spans: Vec<(usize, usize)> = sentence_spans(prompt)
        .into_iter()
        .filter(|&(a, b)| names_tag(&prompt[a..b], tag))
        .collect();
    let gone = spans
        .iter()
        .map(|&(a, b)| prompt[a..b].to_owned())
        .collect();
    (cut_spans(prompt, &spans), gone)
}

/// The sha256 of a prompt's words, in hex.
pub fn sha_of(text: &str) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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
    real(
        &poses(run)
            .join("characters")
            .join(format!("{}.toml", safe(name))),
    )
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
    let mut out: Vec<Character> = fs::read_dir(real_dir(&poses(run).join("characters")))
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

/// `poses/CELL.refs.json`: the pose's own references as the pose editor
/// keeps them (its look, its face, its outline, the other poses it sends).
pub fn refs_path(run: &Path, cell: &str) -> PathBuf {
    real(&poses(run).join(format!("{}.refs.json", safe(cell))))
}

/// The forms a hint sheet has: the whole figure over its colours, the top
/// of it, or the colours alone (`layers::Theme::look_sheet_form`).
pub const HINT_FORMS: [&str; 3] = ["figure", "head", "colours"];

/// The form of the hint sheet the pose's own references say for its calls
/// (`"hint"` in `poses/CELL.refs.json`), when they say one of
/// [`HINT_FORMS`]: it comes before its character's and the theme's
/// (`layers::look_form_of`).
pub fn hint_of(run: &Path, cell: &str) -> Option<String> {
    let v: Value = fs::read_to_string(refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())?;
    v["hint"]
        .as_str()
        .filter(|h| HINT_FORMS.contains(h))
        .map(str::to_owned)
}

/// Whether a pose's figure is small in a wide frame: the run's sheets
/// list the cell in two parts or more and its size is wider than tall (a
/// guest beside the glass he catches or throws, one sprite each). A model
/// sent the whole figure as its hint draws such a figure too large and
/// cuts its head, so its hint sheet is the colours alone
/// (`gp theme pose make`).
pub fn small_in_wide(run: &Path, cell: &str) -> bool {
    sheet_cells(&run.join("sheets"))
        .iter()
        .find(|c| c["cell"].as_str() == Some(cell))
        .is_some_and(|c| {
            c["parts"].as_array().is_some_and(|p| p.len() >= 2)
                && c["size"][0]
                    .as_u64()
                    .zip(c["size"][1].as_u64())
                    .is_some_and(|(w, h)| w > h)
        })
}

/// What [`look_of`] reads that is not the pose's own: the theme's prompt
/// layers and each character's record. A pass over every pose of a run
/// ([`followers_all`]) reads each of them once.
#[derive(Default)]
struct LookShared {
    layers: Option<Option<crate::layers::Layers>>,
    characters: std::collections::BTreeMap<String, Option<Character>>,
}

/// The pose whose picked result `cell`'s calls send as `@look`: the one
/// its own references name, else its character's look anchor. None for a
/// pose that sends no look, one whose look was taken off (kept as `false`)
/// and the anchor itself.
pub fn look_of(run: &Path, cell: &str) -> Option<String> {
    look_in(run, cell, &mut LookShared::default())
}

/// [`look_of`], with the files poses share read from `shared` once read.
fn look_in(run: &Path, cell: &str, shared: &mut LookShared) -> Option<String> {
    let v: Value = fs::read_to_string(refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    if let Some(l) = v["look"].as_str() {
        return (l != cell).then(|| l.to_owned());
    }
    if v["look"] == false {
        return None;
    }
    let r = read(run, cell)?;
    // Its character's look anchor (the character's own record).
    if !r.character.is_empty() {
        let c = shared
            .characters
            .entry(r.character.clone())
            .or_insert_with(|| read_character(run, &r.character));
        if let Some(l) = c
            .as_ref()
            .filter(|c| c.sends_look(cell))
            .and_then(|c| c.look.clone())
        {
            return Some(l);
        }
    }
    // Else the look its character keeps in the theme's prompt layers
    // (`layers::look_of`).
    let p = r.layers.as_ref()?;
    let l = shared
        .layers
        .get_or_insert_with(|| crate::layers::read(run))
        .as_ref()?;
    let look = l.characters.get(&p.character)?.look.trim().to_owned();
    (!look.is_empty() && look != cell).then_some(look)
}

/// Whether the pose's own references say to send its own picked picture
/// as `@own` (`"own": true` in `poses/CELL.refs.json`; GitHub issue 110).
pub fn own_on(run: &Path, cell: &str) -> bool {
    fs::read_to_string(refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["own"] == true)
}

/// The picture a pose sends as `@own`: its record's picked candidate (the
/// one approved, which stays picked after UNLOCK), when its picture is
/// there. None for a pose never approved, and for one whose picked picture
/// was pruned.
pub fn own_picture(run: &Path, cell: &str) -> Option<PathBuf> {
    let sha = read(run, cell)
        .map(|r| r.picked)
        .filter(|p| !p.is_empty())?;
    let f = picture(run, cell, &sha);
    f.is_file().then_some(f)
}

/// The poses that take their look from `cell` ([`look_of`]), in the
/// sheets' order: with any, `cell` is a look anchor. Its picture sends no
/// `@look` itself, so only words steer its style, and every follower's next
/// call copies whatever it becomes (GitHub issue 106: an anchor made again
/// in a batch came out in another style).
pub fn followers(run: &Path, cell: &str) -> Vec<String> {
    followers_all(run).remove(cell).unwrap_or_default()
}

/// Every look anchor of the run with its [`followers`], in one pass: each
/// pose's record and references are read once, the prompt layers and each
/// character's record once for all. A caller that asks of many poses
/// asks this once: [`followers`] for each pose of a run of 1200 read the
/// layers' 44 files 1200 times a pose, and the catalogue of Last Call
/// took over a minute (GitHub issue 230).
pub fn followers_all(run: &Path) -> std::collections::BTreeMap<String, Vec<String>> {
    links_read_once(|| {
        let mut shared = LookShared::default();
        let mut out = std::collections::BTreeMap::<String, Vec<String>>::new();
        for c in cells_of(run) {
            if let Some(l) = look_in(run, &c, &mut shared).filter(|l| *l != c) {
                out.entry(l).or_default().push(c);
            }
        }
        out
    })
}

/// Every pose of the run: the cells of its sheets in their order, then any
/// pose with a record and no cell in the sheets as they are now.
pub(crate) fn cells_of(run: &Path) -> Vec<String> {
    let mut cells: Vec<String> = sheet_cells(&run.join("sheets"))
        .iter()
        .filter_map(|c| c["cell"].as_str().map(str::to_owned))
        .collect();
    // A pose with a record and no cell in the sheets as they are now.
    let mut kept: Vec<String> = fs::read_dir(real_dir(&poses(run)))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .filter_map(|e| {
            record_format::read_toml::<Record>(Kind::Pose, &fs::read_to_string(e.path()).ok()?).ok()
        })
        .map(|r| r.cell)
        .filter(|c| !c.is_empty())
        .collect();
    kept.sort();
    for c in kept {
        if !cells.contains(&c) {
            cells.push(c);
        }
    }
    cells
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

/// The reference rule for a pose of a ported game's character, in the one
/// sentence `gp theme pose make`, the pose editor's GENERATE and REMAKE
/// say when they refuse a call, and both skills quote (GitHub issue 177).
pub const REFERENCE_RULE: &str = "A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture.";

/// The references [`REFERENCE_RULE`] gives a pose: `orig` and `outline`,
/// and `look` when the pose takes its look from another pose.
pub fn rule_refs(sends_look: bool) -> Vec<String> {
    let mut w = vec!["orig".to_owned(), "outline".to_owned()];
    if sends_look {
        w.push("look".to_owned());
    }
    w
}

/// Holds the references a pose's call would send (`sent`, by tag) to
/// [`REFERENCE_RULE`], before any call is paid for: Err names the tags it
/// lacks, with the rule. `sends_look` is whether the pose is one of its
/// character's that takes its look from the look pose. More references
/// than the rule's are no breach of it.
pub fn check_reference_rule(cell: &str, sent: &[String], sends_look: bool) -> Result<(), String> {
    let lacks: Vec<String> = rule_refs(sends_look)
        .into_iter()
        .filter(|t| !sent.contains(t))
        .map(|t| format!("@{t}"))
        .collect();
    if lacks.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{cell}: its call would send {}, without {}. {REFERENCE_RULE} No call was made",
        if sent.is_empty() {
            "no reference".to_owned()
        } else {
            sent.iter()
                .map(|t| format!("@{t}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
        lacks.join(" and ")
    ))
}

/// [`check_reference_rule`] for pose `cell` of a run, whose call would send
/// `sent`: a pose of a character (its record's, or a layered pose's)
/// sends `@look` when its character keeps a look pose that is another
/// pose. A pose of no character is held to no rule.
pub fn check_pose_reference_rule(run: &Path, cell: &str, sent: &[String]) -> Result<(), String> {
    let other = |look: &str| {
        let l = look.trim();
        !l.is_empty() && l != cell
    };
    let sends_look = if let Some(c) = character_of(run, cell) {
        c.look.as_deref().is_some_and(other)
    } else {
        match crate::layers::of(run, cell) {
            Some((l, _, p)) if !p.character.is_empty() => l
                .characters
                .get(&p.character)
                .is_some_and(|c| other(&c.look)),
            _ => return Ok(()),
        }
    };
    check_reference_rule(cell, sent, sends_look)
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
    /// Its picture was taken away by [`prune`] (`gp theme pose prune`): the
    /// line stays for its words, and it can be neither picked nor approved.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pruned: bool,
    /// What the model was sent besides the prompt and references (its
    /// ratio, quality, background) and the result's size. This and the
    /// fields below are kept from the call that made it (GitHub issue 114);
    /// a line written before them has none, and `gp` empty says so.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, String>,
    /// Each reference sent, by content.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<SentRef>,
    /// The shared layers the prompt was composed from, by version.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<crate::layers::LayerVersion>,
    /// The pose's own parts the prompt was composed with; none for a whole
    /// prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<crate::layers::PoseLayers>,
    /// The paid call in the run's ledger, by its key, and its task.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub call: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    /// The pose's figure box when the call was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
    /// gp's version when the call was made.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gp: String,
    /// The call's attempt in the ledger: with `call`, the one call the
    /// line is of (GitHub issue 177).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub attempt: u32,
    /// What made the call: `generate` (gp theme generate and the pose
    /// editor's GENERATE), `make` (gp theme pose make), `remake` (the
    /// editor's REMAKE), `edit` (gp theme pose edit), or `backfill` for a
    /// line written later from the ledger. Empty on a line from before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    /// How the call ended: `made` (a picture, this line's), `refused`
    /// (the model refused it, with its code and reason) or `failed` (it
    /// ended with no picture otherwise). Empty on a line from before,
    /// which is a made one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outcome: String,
    /// A refused or failed call's code and the service's reason.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

impl Candidate {
    /// Whether the line is a picture's: made, or from before `outcome`.
    pub fn is_made(&self) -> bool {
        self.outcome.is_empty() || self.outcome == OUTCOME_MADE
    }
}

/// A candidate line's `outcome` for a call that made a picture.
pub const OUTCOME_MADE: &str = "made";
/// For a call the model refused (a safety or moderation code).
pub const OUTCOME_REFUSED: &str = "refused";
/// For a call that ended with no picture otherwise.
pub const OUTCOME_FAILED: &str = "failed";

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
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

/// The copy of a theme's run that its source folder keeps
/// (`GAME/themes/THEME-src/pose-run`). It is the truth for the theme's
/// approved poses and the decisions about them (GitHub issue 129): an
/// approval's landing, `gp theme pose keep` and `recipe-fill` write it,
/// and the readers that count poses read it when it is there. The run
/// folder in the home ([`run_dir`]) is working space: candidates, sheets
/// and work that is not approved.
pub fn source_run(src: &Path) -> PathBuf {
    src.join("pose-run")
}

/// The file of a home's run folder that names the pose run its theme's
/// source keeps: one line, that folder's path. A run folder with this
/// file is linked (GitHub issue 141).
pub const SOURCE_LINK: &str = "source-run.txt";

/// Links a home's run folder to the pose run its theme's source keeps:
/// from then on the run's text that is committed ([`committed`]) is read
/// and written in `source_run`, and the home keeps the rest, pictures and
/// scratch. Refused when one folder is inside the other.
pub fn link_source(home_run: &Path, source_run: &Path) -> Result<(), String> {
    if home_run.starts_with(source_run) || source_run.starts_with(home_run) {
        return Err(format!(
            "{} and {} are one inside the other, so the run is not linked",
            home_run.display(),
            source_run.display()
        ));
    }
    fs::create_dir_all(home_run).map_err(|e| format!("{}: {e}", home_run.display()))?;
    // The folders a writer of one file expects to be there.
    for d in ["poses", "prompts", "sheets"] {
        let d = source_run.join(d);
        fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let f = home_run.join(SOURCE_LINK);
    // A pass that keeps the links it read reads this one again.
    LINKS.with(|l| {
        if let Some(seen) = l.borrow_mut().as_mut() {
            seen.clear();
        }
    });
    fs::write(&f, format!("{}\n", source_run.display()))
        .map_err(|e| format!("writing {}: {e}", f.display()))
}

thread_local! {
    /// The link files read during a pass ([`links_read_once`]): each
    /// folder asked with what its link file said. None outside a pass.
    static LINKS: std::cell::RefCell<Option<std::collections::HashMap<PathBuf, Option<PathBuf>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `pass`, a read of many files of one run, with each folder's link
/// file ([`SOURCE_LINK`]) read once on this thread and not once for every
/// path [`real`] is asked: a path's folders up to five above it are each
/// asked for a link, so a pass over 1200 poses opened link files tens of
/// thousands of times (GitHub issue 230). A link written during the pass
/// ([`link_source`]) is read again. A pass inside a pass is part of it.
pub fn links_read_once<T>(pass: impl FnOnce() -> T) -> T {
    struct End(bool);
    impl Drop for End {
        fn drop(&mut self) {
            if self.0 {
                LINKS.with(|l| *l.borrow_mut() = None);
            }
        }
    }
    let outer = LINKS.with(|l| {
        let mut l = l.borrow_mut();
        let outer = l.is_none();
        if outer {
            *l = Some(std::collections::HashMap::new());
        }
        outer
    });
    let _end = End(outer);
    pass()
}

/// The source's pose run a home's run folder is linked to, when it is.
pub fn linked_source(home_run: &Path) -> Option<PathBuf> {
    let read = || {
        let t = fs::read_to_string(home_run.join(SOURCE_LINK)).ok()?;
        let t = t.trim();
        (!t.is_empty()).then(|| PathBuf::from(t))
    };
    LINKS.with(|l| match l.borrow_mut().as_mut() {
        Some(seen) => seen
            .entry(home_run.to_path_buf())
            .or_insert_with(read)
            .clone(),
        None => read(),
    })
}

/// Whether the file at `rel`, a path below a run folder with `/`, is text
/// of the run that the theme's source keeps and a commit lands: a pose's
/// record, its candidates' lines, its references and its frame, a
/// character's words, the ledger's parts, the plan and its estimate, the
/// prompt layers, the style, and the sheets' manifest. Never a picture,
/// whatever folder it is in, never a GENERATE's state, a lock or a hidden
/// file, and nothing under the folders that hold what is cut from a ROM
/// or sent to a service (`pieces/`, `requests/`, `elements/`,
/// `element-originals/`, `remakes/`). The originals a pose was cut from
/// (`poses/CELL.origs.jsonl`) name the game's own sprite codes and stay
/// in the home with the pictures they describe.
pub fn committed(rel: &str) -> bool {
    let rel = rel.trim_start_matches('/');
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if name.is_empty()
        || name.starts_with('.')
        || name == SOURCE_LINK
        || name.ends_with(".making.json")
        || name.ends_with(".origs.jsonl")
        || name.ends_with(".lock")
        || matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "wav" | "tmp"
        )
    {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [f] => {
            *f == "plan.json"
                || *f == "estimate.txt"
                || *f == "ledger.jsonl"
                || (f.starts_with("ledger-") && f.ends_with(".jsonl"))
        }
        // Words being tried on one pose, not saved yet.
        ["prompts", "drafts.json"] => false,
        ["prompts" | "style", ..] => true,
        ["sheets", f] => *f == "sheets.json" || *f == "make-again.json",
        ["poses", f] => {
            f.ends_with(".toml")
                || f.ends_with(".candidates.jsonl")
                || f.ends_with(".refs.json")
                || *f == "enhance.json"
        }
        ["poses", "characters", f] => f.ends_with(".toml"),
        ["poses", _, f] => *f == "frame.json",
        _ => false,
    }
}

/// Whether the folder at `rel` below a run folder is one whose files are
/// listed from the source in a linked run: the pose records' folder, the
/// characters', the prompt layers' and the style's. A pose's own folder
/// (`poses/CELL`) holds its pictures and is the home's.
fn committed_dir(rel: &str) -> bool {
    let rel = rel.trim_matches('/');
    rel == "poses"
        || rel == "poses/characters"
        || rel == "prompts"
        || rel.starts_with("prompts/")
        || rel == "style"
        || rel.starts_with("style/")
}

/// The linked run folder `path` is in, with the path below it: the
/// nearest of its parent folders, at most five up, that holds
/// [`SOURCE_LINK`].
fn linked_above(path: &Path) -> Option<(PathBuf, String)> {
    for a in path.ancestors().skip(1).take(5) {
        if let Some(source) = linked_source(a) {
            let rel = path.strip_prefix(a).ok()?;
            let rel = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            return Some((source, rel));
        }
    }
    None
}

/// Where the file `path` of a run folder really is: in the source's pose
/// run when the run is linked and the file is committed text
/// ([`committed`]), else `path` itself. Every reader and writer of such a
/// file goes through this, so a linked run has one copy of it. A path in
/// no linked run folder is returned as it is.
pub fn real(path: &Path) -> PathBuf {
    match linked_above(path) {
        Some((source, rel)) if committed(&rel) => source.join(rel),
        _ => path.to_path_buf(),
    }
}

/// [`real`] for a folder whose committed files are listed
/// (`RUN/poses` for the records, `RUN/prompts`): the source's folder in a
/// linked run, else `dir` itself. A linked run folder itself is not
/// turned: its own files are asked for one by one.
pub fn real_dir(dir: &Path) -> PathBuf {
    match linked_above(dir) {
        Some((source, rel)) if committed_dir(&rel) => source.join(rel),
        _ => dir.to_path_buf(),
    }
}

/// What [`move_to_source`] did, or would.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Moved {
    pub home: PathBuf,
    pub source: PathBuf,
    /// Files the source lacked, by their paths below the run folder.
    pub moved: Vec<String>,
    /// Files of lines that only grow (`.jsonl`) where the source's is the
    /// start of the home's: the home's replaced it.
    pub grown: Vec<String>,
    /// Files the same in both, and those of lines where the home's is the
    /// start of the source's: the home's copy was taken away.
    pub dropped: Vec<String>,
    /// Files that differ with neither side the other's start, each with
    /// why. With any of these nothing is written.
    pub differs: Vec<String>,
    /// Files that differed and were decided by the caller's rule (see
    /// [`move_to_source_taking`]), each with the side taken: `FILE (the
    /// home's)` or `FILE (the source's)`.
    pub decided: Vec<String>,
    /// The pictures a person ruled on that the source lacks, by sha256:
    /// each pose's picked picture, and each picture of a verdict a person
    /// gave with words (the run's `verdicts.jsonl`). They go to the
    /// source's `kept/SHA.png`, which Git LFS keeps. The other candidates'
    /// pictures stay in the home.
    pub pictures: Vec<String>,
    /// The home's files the source now keeps, which nothing reads once the
    /// run is linked, by their paths below the run folder. They are left
    /// where they are: whoever retires them moves them.
    pub unused: Vec<String>,
    /// Whether anything was written (the files copied and the run linked).
    pub written: bool,
}

impl Moved {
    /// What was done, in a few sentences a command says once.
    pub fn words(&self) -> String {
        let n = |v: &[String]| v.len();
        let mut t = format!(
            "{} of the home's run folder {} into the theme's source {}: {} file(s) the source lacked, {} file(s) of lines the home had more of, {} the same in both, and {} picture(s) a person ruled on, as kept/SHA.png. The home's copies are left where they are, and {} of them {} unused once the run is linked.",
            if self.written {
                "Copied the text"
            } else {
                "It would copy the text"
            },
            self.home.display(),
            self.source.display(),
            n(&self.moved),
            n(&self.grown),
            n(&self.dropped),
            n(&self.pictures),
            n(&self.unused),
            if self.written { "are" } else { "would be" },
        );
        if !self.decided.is_empty() {
            t.push_str(&format!(
                " {} file(s) that differed were decided by the newer: {}.",
                n(&self.decided),
                self.decided.join(", ")
            ));
        }
        if !self.differs.is_empty() {
            t.push_str(&format!(
                " Nothing was written: {} file(s) differ and neither is the other's start, for a person to join: {}.",
                n(&self.differs),
                self.differs.join("; ")
            ));
        } else if self.written {
            t.push_str(" The run is linked: its text is read and written in the source from now on, so a commit of the games checkout lands it, and the candidates' pictures stay in the home.");
        }
        t
    }
}

/// The sha256 of each picture of the run a person ruled on: each pose's
/// picked picture, and each picture of a line of the run's
/// `verdicts.jsonl` that has a pose (`cell`) and the person's words.
fn ruled_pictures(run: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut put = |cell: &str, sha: &str| {
        if is_sha256(sha) && !out.iter().any(|(_, s)| s == sha) {
            out.push((cell.to_owned(), sha.to_owned()));
        }
    };
    for cell in cells_of(run) {
        if let Some(r) = read(run, &cell) {
            put(&r.cell, &r.picked);
        }
    }
    for l in fs::read_to_string(run.join("verdicts.jsonl"))
        .unwrap_or_default()
        .lines()
    {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        let (Some(cell), Some(words)) = (v["cell"].as_str(), v["words"].as_str()) else {
            continue;
        };
        if words.trim().is_empty() {
            continue;
        }
        for p in v["pictures"].as_array().into_iter().flatten() {
            if let Some(sha) = p["sha256"].as_str() {
                put(cell, sha);
            }
        }
    }
    out
}

/// Makes a home's run folder a linked one (GitHub issue 141): every file
/// of it that is text the source keeps ([`committed`]) is copied into the
/// source's pose run, with each picture a person ruled on that the source
/// lacks as `kept/SHA.png`, and the run is linked ([`link_source`]). The
/// home's copies stay where they are and are listed in `unused`: nothing
/// reads them once the run is linked. The other pictures and scratch stay
/// in the home. A file the source lacks is copied; one the same in both
/// is left; a file of lines that only grow (`.jsonl`) is the longer of the
/// two when one is the start of the other. Any other file that differs,
/// and a file of lines where each side has lines the other lacks, is
/// listed in `differs`, and then nothing at all is written: a person joins
/// them first. With `write` false it only says what it would do. A run
/// already linked is left.
pub fn move_to_source(home_run: &Path, source_run: &Path, write: bool) -> Result<Moved, String> {
    move_to_source_taking(home_run, source_run, write, &|_| None)
}

/// [`move_to_source`], with `take` deciding a file that differs (its path
/// below the run folder): Some(true) takes the home's, Some(false) keeps
/// the source's, None leaves it in `differs`. A file decided is listed in
/// `decided` with the side taken; the home's taken is copied as a file the
/// source lacked is.
pub fn move_to_source_taking(
    home_run: &Path,
    source_run: &Path,
    write: bool,
    take: &dyn Fn(&str) -> Option<bool>,
) -> Result<Moved, String> {
    let mut m = Moved {
        home: home_run.to_path_buf(),
        source: source_run.to_path_buf(),
        ..Moved::default()
    };
    if home_run.starts_with(source_run) || source_run.starts_with(home_run) {
        return Err(format!(
            "{} and {} are one inside the other",
            home_run.display(),
            source_run.display()
        ));
    }
    if linked_source(home_run).is_some() {
        return Ok(m);
    }
    for rel in files_below(home_run) {
        if !committed(&rel) {
            continue;
        }
        let (h, s) = (home_run.join(&rel), source_run.join(&rel));
        let mine = fs::read(&h).map_err(|e| format!("{}: {e}", h.display()))?;
        let Ok(theirs) = fs::read(&s) else {
            m.moved.push(rel);
            continue;
        };
        if mine == theirs {
            m.dropped.push(rel);
        } else if rel.ends_with(".jsonl") && mine.starts_with(&theirs) {
            m.grown.push(rel);
        } else if rel.ends_with(".jsonl") && theirs.starts_with(&mine) {
            m.dropped.push(rel);
        } else {
            match take(&rel) {
                Some(true) => {
                    m.decided.push(format!("{rel} (the home's)"));
                    m.grown.push(rel);
                }
                Some(false) => {
                    m.decided.push(format!("{rel} (the source's)"));
                    m.dropped.push(rel);
                }
                None if rel.ends_with(".jsonl") => m.differs.push(format!(
                    "{rel}: the home's and the source's each have lines the other lacks"
                )),
                None => m
                    .differs
                    .push(format!("{rel}: the home's and the source's differ")),
            }
        }
    }
    // The pictures a person ruled on, from where the home has them.
    let mut pictures: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (cell, sha) in ruled_pictures(home_run) {
        let to = source_run.join("kept").join(format!("{sha}.png"));
        if file_sha(&to).as_deref() == Some(sha.as_str()) {
            continue;
        }
        let from = [
            home_run.join("kept").join(format!("{sha}.png")),
            picture(home_run, &cell, &sha),
        ]
        .into_iter()
        .find(|f| file_sha(f).as_deref() == Some(sha.as_str()));
        if let Some(from) = from {
            m.pictures.push(sha);
            pictures.push((from, to));
        }
    }
    m.unused = m
        .moved
        .iter()
        .chain(&m.grown)
        .chain(&m.dropped)
        .cloned()
        .collect();
    m.unused.sort();
    if !write || !m.differs.is_empty() {
        return Ok(m);
    }
    let put = |h: &Path, s: &Path| -> Result<(), String> {
        if let Some(d) = s.parent() {
            fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        fs::copy(h, s)
            .map(|_| ())
            .map_err(|e| format!("copying {} to {}: {e}", h.display(), s.display()))
    };
    for rel in m.moved.iter().chain(&m.grown) {
        put(&home_run.join(rel), &source_run.join(rel))?;
    }
    for (h, s) in &pictures {
        put(h, s)?;
    }
    link_source(home_run, source_run)?;
    m.written = true;
    Ok(m)
}

/// Whether the theme's source folder keeps a pose run: a pose of the
/// theme has landed, so the folder holds at least one pose's record
/// (`pose-run/poses/CELL.toml`). An empty folder, or one with other files
/// only, is no pose run: reading it would hide the home's poses.
pub fn has_source_run(src: &Path) -> bool {
    fs::read_dir(poses(&source_run(src)))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            let p = e.path();
            p.is_file()
                && p.extension().is_some_and(|x| x == "toml")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| !s.is_empty() && !s.starts_with('.'))
        })
}

/// How many poses a run folder has approved.
pub fn approved_count(run: &Path) -> usize {
    cells_of(run).iter().filter(|c| approved(run, c)).count()
}

/// One line for a reader of the source's pose run when the home's run
/// has more approved poses than the source and is not linked to it: the
/// source is still what is read, and the line says what it lacks and the
/// command that makes the two one. None when it lacks none, and for a
/// linked run, which has one copy.
pub fn source_behind_words(source_run: &Path, home_run: &Path) -> Option<String> {
    if linked_source(home_run).is_some() {
        return None;
    }
    let (s, h) = (approved_count(source_run), approved_count(home_run));
    (h > s).then(|| {
        format!(
            "the theme's source has {s} approved pose{} and the home's run folder has {h}: the source is what is read, and {} approved in the home only {} not counted until the run is moved into the source (gp theme pose move GAME THEME --write)",
            if s == 1 { "" } else { "s" },
            h - s,
            if h - s == 1 { "is" } else { "are" },
        )
    })
}

/// What [`seed_home`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Seeded {
    /// The home's run folder, and the source's pose run it was made from.
    pub home: PathBuf,
    pub source: PathBuf,
    /// The files copied, by their paths below the run folder.
    pub copied: Vec<String>,
    /// The poses whose picked picture was put where the home's code reads
    /// a candidate's picture (`poses/CELL/SHA.png`).
    pub picked: Vec<String>,
    /// Kept pictures of the source left out because their bytes do not
    /// have the sha256 their names say (a Git LFS pointer not written as
    /// its picture), by their paths.
    pub skipped: Vec<String>,
    /// Whether the home's run folder was linked to the source, whose text
    /// it then reads and writes (GitHub issue 141).
    pub linked: bool,
}

impl Seeded {
    /// Whether anything was copied.
    pub fn made(&self) -> bool {
        self.linked || !self.copied.is_empty() || !self.picked.is_empty()
    }

    /// What was done, in a sentence a command says once.
    pub fn words(&self) -> String {
        let n = self.copied.len();
        let mut t = format!(
            "The home's run folder {} was made from the theme's source {} and linked to it, so the run's text is read and written in the source: {n} picture{} copied, and the picked picture{} of {} pose{} put where the pose editor reads {}. The source keeps no picture of the original's shape (orig, outline): gp theme pose refs with --write makes them again from your ROM.",
            self.home.display(),
            self.source.display(),
            if n == 1 { "" } else { "s" },
            if self.picked.len() == 1 { "" } else { "s" },
            self.picked.len(),
            if self.picked.len() == 1 { "" } else { "s" },
            if self.picked.len() == 1 { "it" } else { "them" },
        );
        if !self.skipped.is_empty() {
            t.push_str(&format!(
                " {} kept picture{} of the source {} left out, since the bytes are not the picture the name says (git lfs pull writes them): {}.",
                self.skipped.len(),
                if self.skipped.len() == 1 { "" } else { "s" },
                if self.skipped.len() == 1 { "was" } else { "were" },
                self.skipped.join(", ")
            ));
        }
        t
    }
}

/// The files of a folder and the folders below it, by their paths below
/// it with `/`, in order.
fn files_below(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![String::new()];
    while let Some(rel) = todo.pop() {
        for e in fs::read_dir(dir.join(&rel)).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let r = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            match fs::metadata(e.path()) {
                Ok(m) if m.is_dir() => todo.push(r),
                Ok(m) if m.is_file() => out.push(r),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Makes a theme's run folder in the home from the pose run its source
/// keeps (GitHub issues 129 and 141): a machine that never made the
/// theme's poses has none. Only when the home's run folder is absent or
/// has no `poses/` folder and is not linked, and the source has pose
/// records. The run is linked to the source ([`link_source`]), so its
/// text (records, candidates' lines, references, frames, layers, ledger,
/// plan) is read and written there and is never copied. The source's
/// other files, `refs/`, `style/` pictures and the kept pictures, are
/// copied to the same path in the home, and each pose's picked picture,
/// which the source keeps as `kept/SHA.png`, is also put at
/// `poses/CELL/SHA.png`, where the home's code reads a candidate's
/// picture. A file the home has is never written over, nothing is ever
/// written in the source, and a second call copies nothing. Left out: a
/// GENERATE's state (`poses/CELL.making.json`), a lock, and a kept
/// picture whose bytes do not have the sha256 its name says. The source
/// keeps no picture of the original's shape, so the home has none after
/// this: `gp theme pose refs --write` makes them from the ROM.
pub fn seed_home(home_run: &Path, source_run: &Path) -> Result<Seeded, String> {
    let mut s = Seeded {
        home: home_run.to_path_buf(),
        source: source_run.to_path_buf(),
        ..Seeded::default()
    };
    if poses(home_run).is_dir()
        || linked_source(home_run).is_some()
        || !poses(source_run).is_dir()
        || home_run.starts_with(source_run)
        || source_run.starts_with(home_run)
    {
        return Ok(s);
    }
    let put = |from: &Path, to: &Path| -> Result<bool, String> {
        if fs::exists(to).unwrap_or(true) {
            return Ok(false);
        }
        if let Some(d) = to.parent() {
            fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        fs::copy(from, to)
            .map(|_| true)
            .map_err(|e| format!("copying {} to {}: {e}", from.display(), to.display()))
    };
    for rel in files_below(source_run) {
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        // The run's text stays in the source alone: the home is linked to
        // it below (GitHub issue 141).
        if name.ends_with(".making.json")
            || name == "run.lock"
            || name.starts_with('.')
            || committed(&rel)
        {
            continue;
        }
        let from = source_run.join(&rel);
        // A kept picture is named by its hash, and is its picture only
        // when its bytes have it.
        if let Some(sha) = rel
            .strip_prefix("kept/")
            .and_then(|n| n.strip_suffix(".png"))
            .filter(|n| is_sha256(n))
            && file_sha(&from).as_deref() != Some(sha)
        {
            s.skipped.push(rel);
            continue;
        }
        if put(&from, &home_run.join(&rel))? {
            s.copied.push(rel);
        }
    }
    for cell in cells_of(source_run) {
        let Some(r) = read(source_run, &cell).filter(|r| !r.picked.is_empty()) else {
            continue;
        };
        let from = source_run
            .join("kept")
            .join(format!("{}.png", safe(&r.picked)));
        if file_sha(&from).as_deref() == Some(r.picked.as_str())
            && put(&from, &picture(home_run, &r.cell, &r.picked))?
        {
            s.picked.push(r.cell);
        }
    }
    link_source(home_run, source_run)?;
    s.linked = true;
    Ok(s)
}

/// [`seed_home`] for a game's theme by its names: the home's run folder
/// from `GAMES/GAME/themes/THEME-src/pose-run`. None when nothing was
/// made, which is every call but the first on a machine without the run.
pub fn seed_home_of(home: &Path, games: Option<&Path>, game: &str, theme: &str) -> Option<Seeded> {
    let src = games?
        .join(game)
        .join("themes")
        .join(format!("{theme}-src"));
    seed_home(&run_dir(home, game, theme), &source_run(&src))
        .ok()
        .filter(Seeded::made)
}

/// The first 12 characters of a sha256, for a line a person reads. A
/// record is a file a person may have edited, so the cut is made on a
/// character's edge: a hash that is no hex never stops a command.
pub fn sha12(s: &str) -> &str {
    match s.char_indices().nth(12) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// What a write of an approved pose's record in the home alone says
/// (GitHub issue 141): the run is not linked to the theme's source, so the
/// change is not in the games checkout.
pub fn home_only_words(game: &str, theme: &str) -> String {
    format!(
        "This change is in the home's run folder only, which is not linked to the theme's source: gp theme pose move {game} {theme} --write copies the run into the source, and from then on every change is written there for a commit to land."
    )
}

/// [`home_only_words`] for a change of a pose's approval or of its
/// picked picture.
pub fn home_only_approval_words(game: &str, theme: &str) -> String {
    home_only_words(game, theme)
}

fn poses(run: &Path) -> PathBuf {
    run.join("poses")
}

pub fn record_path(run: &Path, cell: &str) -> PathBuf {
    real(&poses(run).join(format!("{}.toml", safe(cell))))
}

/// `poses/CELL.candidates.jsonl`: the lines of the pose's calls.
pub fn candidates_path(run: &Path, cell: &str) -> PathBuf {
    real(&poses(run).join(format!("{}.candidates.jsonl", safe(cell))))
}

/// A candidate's picture.
pub fn picture(run: &Path, cell: &str, sha: &str) -> PathBuf {
    poses(run)
        .join(safe(cell))
        .join(format!("{}.png", safe(sha)))
}

/// The pose's record, when it has one. A record whose format line this gp
/// does not read is none, and says so on stderr (gp_theme::record_format;
/// a record with no line is version 1).
pub fn read(run: &Path, cell: &str) -> Option<Record> {
    let f = record_path(run, cell);
    record_format::read_toml(Kind::Pose, &fs::read_to_string(&f).ok()?)
        .inspect_err(|e| refused(&f, e))
        .ok()
}

/// Says on stderr that a record was not read because of its format line.
fn refused(f: &Path, e: &str) {
    if e.starts_with("its format is") {
        eprintln!("{}: {e}", f.display());
    }
}

pub fn write(run: &Path, r: &Record) -> Result<(), String> {
    let f = record_path(run, &r.cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let text = record_format::toml_text(Kind::Pose, r)?;
    fs::write(&f, text).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// Whether the pose is approved, so locked.
pub fn approved(run: &Path, cell: &str) -> bool {
    read(run, cell).is_some_and(|r| r.approved)
}

/// Every result made for the pose, oldest first: the lines of its calls
/// that made a picture ([`Candidate::is_made`]).
pub fn candidates(run: &Path, cell: &str) -> Vec<Candidate> {
    call_lines(run, cell)
        .into_iter()
        .filter(Candidate::is_made)
        .collect()
}

/// Every line of the pose's candidates file, oldest first: the pictures
/// made and the calls refused or failed (GitHub issue 177).
pub fn call_lines(run: &Path, cell: &str) -> Vec<Candidate> {
    let f = candidates_path(run, cell);
    fs::read_to_string(&f)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            record_format::read_json(Kind::PoseCandidate, l)
                .inspect_err(|e| refused(&f, e))
                .ok()
        })
        .collect()
}

/// A paid call that ended with no picture, as its pose's candidates file
/// keeps it (GitHub issue 177).
#[derive(Debug, Clone, Default)]
pub struct Unmade {
    /// The call's key in the ledger, and its attempt.
    pub call: String,
    pub attempt: u32,
    pub task: String,
    pub model: String,
    /// What it cost (0 for a refund).
    pub credits: u32,
    /// [`OUTCOME_REFUSED`] or [`OUTCOME_FAILED`].
    pub outcome: String,
    /// The service's code and its reason, in its words.
    pub code: String,
    pub reason: String,
    /// [`Candidate::origin`]; empty: said from the call's kind.
    pub origin: String,
}

/// The outcome of a call that ended with `code`: refused when the code is
/// the model's safety or moderation check's, else failed.
pub fn unmade_outcome(code: &str) -> &'static str {
    let c = code.to_ascii_uppercase();
    if c.contains("SAFETY") || c.contains("MODERATION") {
        OUTCOME_REFUSED
    } else {
        OUTCOME_FAILED
    }
}

/// Keeps a paid call of the pose that ended with no picture as a line of
/// its candidates file, with no picture and its code and reason. A call
/// (its key and attempt) the file already has a line of is not written
/// again. The line goes in one write ([`gp_evidence::jsonl::append`]).
pub fn add_unmade(run: &Path, cell: &str, u: &Unmade) -> Result<bool, String> {
    if call_lines(run, cell)
        .iter()
        .any(|c| !u.call.is_empty() && c.call == u.call && c.attempt == u.attempt)
    {
        return Ok(false);
    }
    let c = Candidate {
        sha256: String::new(),
        round: 0,
        model: u.model.clone(),
        credits: u.credits,
        outline: None,
        prompt: String::new(),
        refs: Vec::new(),
        made_ms: now_ms(),
        pruned: false,
        settings: std::collections::BTreeMap::new(),
        references: Vec::new(),
        layers: Vec::new(),
        own: None,
        call: u.call.clone(),
        task: u.task.clone(),
        figure_box: None,
        gp: GP_VERSION.to_owned(),
        attempt: u.attempt,
        origin: if u.origin.is_empty() {
            origin_of_call(&u.call).to_owned()
        } else {
            u.origin.clone()
        },
        outcome: if u.outcome.is_empty() {
            unmade_outcome(&u.code).to_owned()
        } else {
            u.outcome.clone()
        },
        code: u.code.clone(),
        reason: u.reason.clone(),
    };
    let f = candidates_path(run, cell);
    let line = serde_json::to_string(&c).map_err(|e| e.to_string())? + "\n";
    gp_evidence::jsonl::append(&f, &line).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(true)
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

/// The rest of what made a result, kept with its candidate so an approval
/// has the whole recipe to copy (GitHub issue 114).
#[derive(Debug, Clone, Default)]
pub struct Sent {
    pub settings: std::collections::BTreeMap<String, String>,
    pub references: Vec<SentRef>,
    pub layers: Vec<crate::layers::LayerVersion>,
    pub own: Option<crate::layers::PoseLayers>,
    pub call: String,
    pub task: String,
    pub figure_box: Option<[u32; 4]>,
    /// The call's attempt in the ledger, and what made the call
    /// ([`Candidate::origin`]; empty: said from the call's kind).
    pub attempt: u32,
    pub origin: String,
}

/// What made a call, from its id in the ledger when nothing else says:
/// `edit:CELL` is gp theme pose edit's, any other a generate's.
pub fn origin_of_call(call: &str) -> &'static str {
    if call.starts_with("edit:") {
        "edit"
    } else {
        "generate"
    }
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
    add_candidate_sent(run, cell, result, made, None)
}

/// [`add_candidate`], with the rest of what the call sent (`sent`), kept
/// in the candidate's line with gp's version. Without it the line is as a
/// gp before the recipe wrote it, and an approval says `unknown` for what
/// it lacks.
pub fn add_candidate_sent(
    run: &Path,
    cell: &str,
    result: &Path,
    made: &Made,
    sent: Option<&Sent>,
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
        // The same picture made again after a prune took it: it is back.
        if c.pruned {
            let pic = picture(run, cell, &sha);
            fs::write(&pic, &bytes).map_err(|e| format!("writing {}: {e}", pic.display()))?;
            mark_pruned(run, cell, std::slice::from_ref(&sha), false)?;
            return Ok(Candidate {
                pruned: false,
                ..c.clone()
            });
        }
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
        pruned: false,
        settings: sent.map(|s| s.settings.clone()).unwrap_or_default(),
        references: sent.map(|s| s.references.clone()).unwrap_or_default(),
        layers: sent.map(|s| s.layers.clone()).unwrap_or_default(),
        own: sent.and_then(|s| s.own.clone()),
        call: sent.map(|s| s.call.clone()).unwrap_or_default(),
        task: sent.map(|s| s.task.clone()).unwrap_or_default(),
        figure_box: sent.and_then(|s| s.figure_box),
        gp: sent.map(|_| GP_VERSION.to_owned()).unwrap_or_default(),
        attempt: sent.map_or(0, |s| s.attempt),
        origin: sent
            .map(|s| {
                if s.origin.is_empty() {
                    origin_of_call(&s.call).to_owned()
                } else {
                    s.origin.clone()
                }
            })
            .unwrap_or_default(),
        outcome: OUTCOME_MADE.to_owned(),
        code: String::new(),
        reason: String::new(),
    };
    let f = candidates_path(run, cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
        .map_err(|e| format!("{}: {e}", f.display()))?;
    // The line and its newline in one write, so a line another process
    // appends at the same time is never inside it (local file systems).
    let line = record_format::json_line(Kind::PoseCandidate, &c)? + "\n";
    out.write_all(line.as_bytes())
        .map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(c)
}

/// The pose as the panel shows it: its record, or one seeded from its
/// last candidate (the prompt its call sent, its model and references),
/// with every candidate. A pose that composes its prompt from the theme's
/// layers shows the composed prompt, with the references its approved
/// picture was made with for an approved pose and its record's for any
/// other ([`show_sent`] takes the references a caller knows).
pub fn show(run: &Path, cell: &str) -> Value {
    show_sent(run, cell, None)
}

/// [`show`], with the references the pose's next call sends, by tag, when
/// the caller knows them (the page server does, from the run's options): a
/// layered pose's prompt is composed with them.
pub fn show_sent(run: &Path, cell: &str, sent: Option<&[String]>) -> Value {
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
    // A pose with no words yet starts from its character's newest approved
    // prompt, the pose sentence its own (GitHub issue 91).
    if rec.prompt.trim().is_empty() && rec.character.is_empty() {
        let sheets = run.join("sheets");
        if let Some(a) = newest_approved(run, &same_character(&sheets, cell)) {
            v["prompt"] = json!(with_pose_sentence(
                &a.prompt,
                cell_pose_sentence(&sheets, cell).as_deref()
            ));
            v["starts_from"] = json!(a.cell);
        }
    }
    // The words that made an approved pose's picture and the references
    // that call sent: the record's own, or, for one approved before they
    // were kept, its picked candidate's line.
    let made_with = rec.approved.then(|| {
        let line = cands.iter().find(|c| c.sha256 == rec.picked);
        if rec.approved_prompt.is_empty() {
            (
                line.map(|c| c.prompt.clone()).unwrap_or_default(),
                line.map(|c| c.refs.clone()).unwrap_or_default(),
            )
        } else {
            (rec.approved_prompt.clone(), rec.approved_refs.clone())
        }
    });
    // A layered pose's prompt is the one composed from the theme's layers
    // as they are now: its record's `prompt` is only what it sent before,
    // and comparing that with the approved words said nearly every approved
    // layered pose was made with other words (GitHub issue 111).
    let composed = rec.layers.as_ref().and_then(|p| {
        let l = crate::layers::read(run)?;
        let sent = match (sent, &made_with) {
            (Some(s), _) => s.to_vec(),
            (None, Some((_, refs))) => refs.clone(),
            (None, None) => rec.refs.clone(),
        };
        Some(crate::layers::compose(&l, p, &sent).text)
    });
    let now = composed.as_deref().unwrap_or(&rec.prompt);
    // An approved pose shows the words that made its picture beside the
    // prompt its next call would send, and how the two differ.
    if let Some((words, refs)) = made_with {
        if !words.trim().is_empty() {
            let d = changed_sentences(&words, now);
            v["approved_differs"] = json!(plain(&words) != plain(now));
            v["approved_diff"] = json!({"added": d.added, "dropped": d.dropped});
            v["approved_prompt"] = json!(words);
            v["approved_refs"] = json!(refs);
        }
    } else if let Some(o) = v.as_object_mut() {
        // An unlocked pose keeps them in its record and shows none.
        o.remove("approved_prompt");
        o.remove("approved_refs");
        o.remove("approved_recipe");
    }
    // An approved pose's recipe as one line and as text to read.
    if let Some(r) = rec.approved_recipe.as_ref().filter(|_| rec.approved) {
        v["approved_recipe_line"] = json!(r.line());
        v["approved_recipe_text"] = json!(r.text());
    }
    // Whether the approved prompt it copied has changed since.
    if !rec.copied_from.is_empty() {
        v["copied_behind"] = json!(
            read(run, &rec.copied_from).is_none_or(|a| sha_of(&a.prompt) != rec.copied_sha256)
        );
    }
    // A character's pose shows the prompt its next call sends, made of its
    // character's words now, and those words apart (shown, not edited, per
    // pose).
    if let Some(c) = character_of(run, cell) {
        v["prompt"] = json!(c.prompt(cell, &rec.pose_line));
        v["shared"] = json!(c.shared(cell).join("\n"));
        v["character_record"] = json!(c);
    }
    if let Some(text) = &composed {
        v["prompt"] = json!(text);
    }
    // Every candidate, a pruned one with its mark and no picture.
    v["candidates"] = json!(cands);
    // The poses that take their look from this one: with any it is a look
    // anchor, made again only on its own (GitHub issue 106).
    v["anchor_of"] = json!(followers(run, cell));
    // Which of its sentences other poses share, read from the prompts as
    // they are kept.
    v["marks"] = json!(sentence_marks(run, cell));
    // The frame `gp theme generate --enhance` drew for it: its size in
    // game pixels and whether its 4x original is kept.
    let frame: Value = fs::read_to_string(frame_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    v["size"] = frame["size"].clone();
    v["original"] = json!(original_path(run, cell).is_file());
    v["figure_box"] = json!(rec.figure_box);
    v
}

/// The size of the pose's original (`poses/CELL/original.png`) in its own
/// pixels, 4 a game pixel, from the frame `gp theme generate --enhance`
/// kept; None when no frame is kept yet.
pub fn original_size(run: &Path, cell: &str) -> Option<[u32; 2]> {
    let frame: Value =
        serde_json::from_str(&fs::read_to_string(frame_path(run, cell)).ok()?).ok()?;
    let side = |k: usize| frame["size"][k].as_u64().map(|n| n as u32 * 4);
    Some([side(0)?, side(1)?]).filter(|s| s[0] > 0 && s[1] > 0)
}

/// Sets or clears where the pose's figure is in its original
/// ([`Record::figure_box`]), keeping the rest of its record. Refused for an
/// approved pose, for a box with no width or height, and for one that
/// leaves the original when its size is known.
pub fn set_figure_box(run: &Path, cell: &str, to: Option<[u32; 4]>) -> Result<Record, String> {
    let mut r = seeded(run, cell);
    if r.approved {
        return Err(format!(
            "{cell} is approved, so locked: UNLOCK it to change its figure box"
        ));
    }
    if let Some([x, y, w, h]) = to {
        if w == 0 || h == 0 {
            return Err(format!(
                "{cell}: a figure box needs a width and a height, and {w} by {h} has none"
            ));
        }
        if let Some([ow, oh]) = original_size(run, cell)
            && (u64::from(x) + u64::from(w) > u64::from(ow)
                || u64::from(y) + u64::from(h) > u64::from(oh))
        {
            return Err(format!(
                "{cell}: the box {x},{y} {w} by {h} leaves its original, which is {ow} by {oh} pixels"
            ));
        }
    }
    r.figure_box = to;
    write(run, &r)?;
    Ok(r)
}

/// `poses/CELL/frame.json`: the frame's size in game pixels and where its
/// result is pasted in the sheet, as `gp theme generate --enhance` wrote.
pub fn frame_path(run: &Path, cell: &str) -> PathBuf {
    real(&poses(run).join(safe(cell)).join("frame.json"))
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
    approve_placed(run, cell, sha, None)
}

/// [`approve`], with where the caller pasted the candidate (`placed`; the
/// pose editor's APPROVE). Without it the recipe keeps the paste the run's
/// last call kept for the pose (`poses/CELL/frame.json`).
pub fn approve_placed(
    run: &Path,
    cell: &str,
    sha: Option<&str>,
    placed: Option<Placed>,
) -> Result<Record, String> {
    let cands = candidates(run, cell);
    let c = match sha {
        Some(s) => cands.iter().find(|c| c.sha256 == s),
        None => cands.last(),
    }
    .ok_or_else(|| match sha {
        Some(s) => format!("{cell} has no candidate {s}"),
        None => format!("{cell} has no candidate to approve: make one first"),
    })?;
    if c.pruned {
        return Err(format!(
            "{cell}: candidate {} was pruned, so its picture is gone and it can't be approved; its words are still in the pose's candidates",
            c.sha256
        ));
    }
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
    take_candidates_character(&mut r, c);
    r.picked.clone_from(&c.sha256);
    r.approved = true;
    // An approval taken off before is history now: the verdicts file
    // keeps it.
    r.unapproved = None;
    r.approved_ms = now_ms();
    r.approved_prompt.clone_from(&c.prompt);
    r.approved_refs.clone_from(&c.refs);
    r.approved_recipe = Some(recipe_of(run, &r, Some(c), placed));
    write(run, &r)?;
    Ok(r)
}

/// The record's character becomes the one candidate `c` was made as, when
/// it says one: an approved picture is shown and fitted as its own
/// character's (GitHub issue 144: AD05's round 1, made as bluehoop, was
/// approved while the record said redhoop, from a later call).
fn take_candidates_character(r: &mut Record, c: &Candidate) {
    let Some(who) = c
        .own
        .as_ref()
        .map(|o| o.character.as_str())
        .filter(|w| !w.is_empty())
    else {
        return;
    };
    let l = r.layers.get_or_insert_with(Default::default);
    if l.character != who {
        who.clone_into(&mut l.character);
    }
}

/// The record with its character taken from candidate `sha`, written
/// (APPROVE, before it decides the fit's colour bank by the character).
pub fn take_character_of(run: &Path, cell: &str, sha: &str) -> Result<(), String> {
    let Some(c) = candidates(run, cell).into_iter().find(|c| c.sha256 == sha) else {
        return Ok(());
    };
    let Some(mut r) = read(run, cell) else {
        return Ok(());
    };
    let was = r.layers.as_ref().map(|l| l.character.clone());
    take_candidates_character(&mut r, &c);
    if r.layers.as_ref().map(|l| l.character.clone()) == was {
        return Ok(());
    }
    write(run, &r)
}

/// The paste the run's last call kept for the pose
/// (`poses/CELL/frame.json`), as a recipe keeps it.
fn kept_paste(run: &Path, cell: &str) -> Option<Placed> {
    let frame: Value =
        serde_json::from_str(&fs::read_to_string(frame_path(run, cell)).ok()?).ok()?;
    let side = |k: &str| serde_json::from_value::<[u32; 4]>(frame["paste"][k].clone()).ok();
    Some(Placed {
        rect: side("rect")?,
        fit_to: side("fit_to"),
        figure: frame["paste"]["figure"] == true,
        placement: String::new(),
    })
}

/// The recipe of an approval of `r` with candidate `c`, copied from the
/// candidate's line and the record as they stand. `c` None (the picked
/// candidate's line is gone) and every field a line written before the
/// recipe lacks say `unknown`.
fn recipe_of(
    run: &Path,
    r: &Record,
    c: Option<&Candidate>,
    placed: Option<Placed>,
) -> ApprovedRecipe {
    let word = |s: &str| {
        if s.is_empty() {
            UNKNOWN.to_owned()
        } else {
            s.to_owned()
        }
    };
    // A line with gp's version was written with the whole of what was sent.
    let whole = c.filter(|c| !c.gp.is_empty());
    let paste = placed.or_else(|| kept_paste(run, &r.cell)).map(|mut p| {
        r.recipe.placement.clone_into(&mut p.placement);
        p
    });
    ApprovedRecipe {
        candidate: r.picked.clone(),
        model: word(c.map_or("", |c| c.model.as_str())),
        prompt: word(c.map_or(r.approved_prompt.as_str(), |c| c.prompt.as_str())),
        call: word(whole.map_or("", |c| c.call.as_str())),
        task: word(whole.map_or("", |c| c.task.as_str())),
        gp: word(whole.map_or("", |c| c.gp.as_str())),
        made_ms: c
            .filter(|c| c.made_ms > 0)
            .map_or_else(Kept::unknown, |c| Kept::Is(c.made_ms)),
        approved_ms: r.approved_ms,
        outline: match c {
            Some(c) => c
                .outline
                .map_or_else(|| Kept::Not("not measured".to_owned()), Kept::Is),
            None => Kept::unknown(),
        },
        figure_box: r.figure_box.map_or_else(Kept::none, Kept::Is),
        settings: whole.map_or_else(Kept::unknown, |c| Kept::Is(c.settings.clone())),
        paste: paste.map_or_else(Kept::unknown, Kept::Is),
        references: whole.map_or_else(Kept::unknown, |c| Kept::Is(c.references.clone())),
        layers: match whole {
            Some(c) if c.own.is_some() => Kept::Is(c.layers.clone()),
            Some(_) => Kept::none(),
            None => Kept::unknown(),
        },
        own: match whole {
            Some(c) => c.own.clone().map_or_else(Kept::none, Kept::Is),
            None => Kept::unknown(),
        },
    }
}

/// One approved pose as `gp theme pose recipe-fill` leaves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Filled {
    pub cell: String,
    /// The fields filled now, by name; `recipe` for a recipe made whole.
    pub filled: Vec<String>,
    /// The fields that still say `unknown`.
    pub unknown: Vec<String>,
}

/// The files a ledger is kept in, in the order their lines were written.
/// `file` is the one a run appends to (`ledger.jsonl`). The parts turned
/// out of it are beside it, one or more a month (`ledger-2026-11.jsonl`,
/// then `ledger-2026-11-b.jsonl`), so no file grows past what a games
/// repo takes. A part's name less its `.jsonl` sorts in the order the
/// parts were written, and `file` comes last. Only files that are there
/// are listed.
pub fn ledger_parts(file: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (
        file.parent(),
        file.file_stem().map(|s| s.to_string_lossy().into_owned()),
    ) else {
        return Vec::new();
    };
    let start = format!("{stem}-");
    let mut parts: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| Some(n.strip_suffix(".jsonl")?.to_owned()))
        .filter(|n| n.starts_with(&start))
        .collect();
    parts.sort();
    let mut out: Vec<PathBuf> = parts
        .iter()
        .map(|n| dir.join(format!("{n}.jsonl")))
        .collect();
    if file.is_file() {
        out.push(file.to_path_buf());
    }
    out
}

/// A ledger's whole text: each of its files ([`ledger_parts`]) in order.
/// A part that ends with no line end gets one, so its last line is not
/// joined to the next file's first. Empty when no file is there.
pub fn ledger_text_of(file: &Path) -> String {
    let mut text = String::new();
    for f in ledger_parts(file) {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&fs::read_to_string(&f).unwrap_or_default());
    }
    text
}

/// A run folder's ledger file, the one that is written (`ledger.jsonl`):
/// the source's in a linked run ([`real`]). Its earlier parts are beside
/// it ([`ledger_parts`]).
pub fn ledger_file(run: &Path) -> PathBuf {
    real(&run.join("ledger.jsonl"))
}

/// The whole text of a run folder's ledger ([`ledger_text_of`] of its
/// `ledger.jsonl`).
pub fn ledger_text(run: &Path) -> String {
    ledger_text_of(&ledger_file(run))
}

/// The files of a run folder's ledger by their names below the folder,
/// in the order their lines were written.
pub fn ledger_names(run: &Path) -> Vec<String> {
    ledger_parts(&ledger_file(run))
        .iter()
        .filter_map(|f| Some(f.file_name()?.to_string_lossy().into_owned()))
        .collect()
}

/// The ledger's call that downloaded the picture `sha`, as (key, task):
/// its `downloaded` line notes the result's sha256.
fn ledger_call(run: &Path, sha: &str) -> Option<(String, String)> {
    let text = ledger_text(run);
    let lines: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let done = lines
        .iter()
        .find(|e| e["event"] == "downloaded" && e["note"] == sha)?;
    let key = done["key"].as_str()?.to_owned();
    let task = lines
        .iter()
        .rev()
        .find(|e| {
            e["key"] == done["key"] && e["attempt"] == done["attempt"] && e["task"].is_string()
        })
        .and_then(|e| e["task"].as_str())
        .unwrap_or("")
        .to_owned();
    Some((key, task))
}

/// The record `gp theme generate --enhance` wrote beside the pose's last
/// result (`CELL.enhanced.json` under the run's sheets), when that result
/// is still the picture `sha`: the call's ratio, quality and references.
fn enhance_record(run: &Path, cell: &str, sha: &str) -> Option<Value> {
    let name = format!("{}.enhanced.json", safe(cell));
    let mut todo = vec![(run.join("sheets"), 0)];
    while let Some((d, depth)) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && depth < 3 {
                todo.push((p, depth + 1));
            } else if p.file_name().is_some_and(|n| n.to_string_lossy() == name)
                && file_sha(&p.with_extension("png")).as_deref() == Some(sha)
            {
                return serde_json::from_str(&fs::read_to_string(&p).ok()?).ok();
            }
        }
    }
    None
}

/// The versions of the shared layers whose words the approved prompt
/// `words` holds, for the layers pose `p` composes from: of each layer's
/// saves the newest whose words are in the prompt, a `{...}` place in them
/// standing for any words.
fn layers_held(
    run: &Path,
    p: &crate::layers::PoseLayers,
    words: &str,
) -> Vec<crate::layers::LayerVersion> {
    let Some(l) = crate::layers::read(run) else {
        return Vec::new();
    };
    let had = plain(words);
    let holds = |text: &str| {
        let t = plain(text);
        let mut pieces = Vec::new();
        let mut rest = t.as_str();
        while let Some(i) = rest.find('{') {
            pieces.push(&rest[..i]);
            rest = rest[i..].find('}').map_or("", |j| &rest[i + j + 1..]);
        }
        pieces.push(rest);
        !t.is_empty() && pieces.iter().all(|x| had.contains(x.trim()))
    };
    crate::layers::keys_of(&l, p)
        .into_iter()
        .filter(|k| crate::layers::uses(p, k))
        .filter_map(|k| {
            let v = crate::layers::history(run, Some(&k))
                .into_iter()
                .rev()
                .find(|v| holds(&v.text))?;
            Some(crate::layers::LayerVersion {
                layer: k,
                sha256: v.sha256,
            })
        })
        .collect()
}

/// Fills approved poses' recipes from what the run still records (`gp
/// theme pose recipe-fill`): a pose approved before the recipe was kept
/// gets one from its picked candidate's line, and each field that says
/// `unknown` is looked for: the call and its task in the ledger (the line
/// that downloaded the picture), the settings and each reference's hash in
/// the record the enhance run wrote beside the pose's last result when
/// that result is still the approved picture, and the layers' versions in
/// the history, by the words the approved prompt holds. What nothing
/// records stays `unknown`. With `write` the records are written; without,
/// nothing is and the reply says what would be.
pub fn recipe_fill(run: &Path, write_it: bool) -> Result<Vec<Filled>, String> {
    recipe_fill_from(run, &[], write_it)
}

/// [`recipe_fill`] for the records of `run`, with what `run` does not
/// record looked for in each folder of `also` in turn: the theme's source
/// keeps the approved records, and the run folder in the home may still
/// record what made them (a candidate's line, the ledger, the enhance
/// run's record, the layers' history). Only `run`'s records are written.
pub fn recipe_fill_from(run: &Path, also: &[&Path], write_it: bool) -> Result<Vec<Filled>, String> {
    let places: Vec<&Path> = std::iter::once(run).chain(also.iter().copied()).collect();
    let mut out = Vec::new();
    for cell in cells_of(run) {
        let Some(mut r) = read(run, &cell).filter(|r| r.approved) else {
            continue;
        };
        let line = places.iter().find_map(|p| {
            candidates(p, &cell)
                .into_iter()
                .find(|c| c.sha256 == r.picked)
        });
        let mut filled: Vec<String> = Vec::new();
        let mut a = match r.approved_recipe.clone() {
            Some(a) => a,
            None => {
                filled.push("recipe".to_owned());
                let paste = places.iter().find_map(|p| kept_paste(p, &r.cell));
                recipe_of(run, &r, line.as_ref(), paste)
            }
        };
        let was = a.clone();
        // What another place's record of the same picture knows comes
        // first: the home's record can be fuller than the source's.
        let mut taken: Vec<&'static str> = Vec::new();
        for p in also {
            if let Some(theirs) = read(p, &cell)
                .filter(|o| o.picked == r.picked)
                .and_then(|o| o.approved_recipe)
            {
                taken.extend(a.take_known(&theirs));
            }
        }
        if (a.call == UNKNOWN || a.task == UNKNOWN)
            && let Some((key, task)) = places.iter().find_map(|p| ledger_call(p, &r.picked))
        {
            a.call = key;
            if !task.is_empty() {
                a.task = task;
            }
        }
        if (a.settings.is_unknown() || a.references.is_unknown())
            && let Some((run, rec)) = places
                .iter()
                .find_map(|p| Some((*p, enhance_record(p, &cell, &r.picked)?)))
        {
            if a.settings.is_unknown() {
                let mut s = std::collections::BTreeMap::new();
                for k in ["ratio", "quality"] {
                    if let Some(v) = rec[k].as_str() {
                        s.insert(k.to_owned(), v.to_owned());
                    }
                }
                a.settings = Kept::Is(s);
            }
            if a.references.is_unknown()
                && let Some(refs) = rec["references"].as_array()
            {
                a.references = Kept::Is(
                    refs.iter()
                        .map(|x| {
                            sent_ref(
                                run,
                                &cell,
                                x["tag"].as_str().unwrap_or(""),
                                Path::new(x["file"].as_str().unwrap_or("")),
                                x["sha256"].as_str().unwrap_or(""),
                                None,
                            )
                        })
                        .collect(),
                );
            }
        }
        if a.layers.is_unknown() || a.own.is_unknown() {
            match &r.layers {
                // Its own parts as the record has them, when the approved
                // prompt holds each of them: the pose was locked since.
                Some(p)
                    if [&p.pose, &p.extra]
                        .into_iter()
                        .chain(p.replace.values())
                        .all(|t| plain(&a.prompt).contains(&plain(t))) =>
                {
                    let held = places
                        .iter()
                        .map(|at| layers_held(at, p, &a.prompt))
                        .find(|h| !h.is_empty())
                        .unwrap_or_default();
                    if !held.is_empty() {
                        a.layers = Kept::Is(held);
                        a.own = Kept::Is(p.clone());
                    }
                }
                Some(_) => {}
                None => {
                    a.layers = Kept::none();
                    a.own = Kept::none();
                }
            }
        }
        if a.model == UNKNOWN
            && let Some(c) = &line
        {
            a.model.clone_from(&c.model);
        }
        for (k, same) in [
            ("call", a.call == was.call),
            ("task", a.task == was.task),
            ("settings", a.settings == was.settings),
            ("references", a.references == was.references),
            ("layers", a.layers == was.layers),
            ("own", a.own == was.own),
            ("model", a.model == was.model),
        ] {
            if !same && !filled.iter().any(|f| f == "recipe") {
                filled.push(k.to_owned());
            }
        }
        // A field only the other place's record knew is filled too.
        for k in taken {
            if !filled.iter().any(|f| f == "recipe" || f == k) {
                filled.push(k.to_owned());
            }
        }
        let unknown = a.unknown().into_iter().map(str::to_owned).collect();
        if write_it && r.approved_recipe.as_ref() != Some(&a) {
            r.approved_recipe = Some(a);
            write(run, &r)?;
        }
        out.push(Filled {
            cell,
            filled,
            unknown,
        });
    }
    Ok(out)
}

/// One approved pose as `gp theme pose recipe-check` reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checked {
    pub cell: String,
    /// Whether the record has a recipe at all.
    pub recipe: bool,
    /// The fields that say `unknown` (every field, with no recipe).
    pub unknown: Vec<String>,
    /// The pictures the recipe names that the run no longer has, each in
    /// words.
    pub missing: Vec<String>,
    /// The decision that its approved picture stays, while it stands
    /// ([`standing`]), in its words: `by WHO on DATE: WHY`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// A decision its record keeps that no longer counts, with why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_fallen: Option<String>,
}

impl Checked {
    pub fn complete(&self) -> bool {
        self.recipe && self.unknown.is_empty() && self.missing.is_empty()
    }

    /// Whether nothing is left to do for the recipe: it is complete, or
    /// what it lacks is only fields that say `unknown` and a decision that
    /// stands keeps the pose's approved picture as it is. A picture the
    /// recipe names that the run no longer has is settled by no decision.
    pub fn settled(&self) -> bool {
        self.complete() || (self.kept.is_some() && self.missing.is_empty())
    }
}

/// Each approved pose of the run whose record keeps a decision that its
/// approved picture stays, in the run's order, with how the decision
/// stands now ([`standing`]). A pose that is not approved now is left
/// out, as [`recipe_check`] leaves it out: its record may still hold the
/// table, and it is no pose kept as approved. Reads only.
pub fn decisions(run: &Path) -> Vec<(String, Standing)> {
    cells_of(run)
        .into_iter()
        .filter_map(|cell| {
            let r = read(run, &cell).filter(|r| r.approved)?;
            let s = standing(run, &r)?;
            Some((cell, s))
        })
        .collect()
}

/// A record's decision as [`Checked`] says it: its words while it stands,
/// else why it no longer counts. The pose editor's page says a pose's
/// decision in these words too.
pub fn checked_decision(run: &Path, r: &Record) -> (Option<String>, Option<String>) {
    match standing(run, r) {
        None => (None, None),
        Some(s) if s.stands() => (Some(s.decision.words()), None),
        Some(s) => (
            None,
            Some(format!(
                "a decision to keep its approved picture, by {} on {}, no longer counts: {}",
                s.decision.by,
                s.decision.at,
                s.fallen.join("; ")
            )),
        ),
    }
}

/// Whether the run still has the picture a recipe's reference names: its
/// bytes kept by their hash (`kept/SHA.png`), the candidate it was, or the
/// file it was sent from, still with those bytes.
fn has_picture(run: &Path, x: &SentRef) -> bool {
    let is = |f: PathBuf| file_sha(&f).as_deref() == Some(x.sha256.as_str());
    run.join("kept")
        .join(format!("{}.png", safe(&x.sha256)))
        .is_file()
        || (!x.candidate.is_empty() && is(picture(run, &x.pose, &x.candidate)))
        || (x.from == "file" && is(run.join(&x.file)))
}

/// Each approved pose of the run with what its recipe lacks (`gp theme
/// pose recipe-check`; GitHub issue 114): the fields that say `unknown`,
/// and each picture it names by hash that the run no longer has. The
/// approved picture itself, a look, the pose's own earlier picture and a
/// file of the run's `refs/` are looked for; a picture of the original's
/// own art (its frame, its outline, another pose's original) is named by
/// hash only and drawn again from the player's ROM, so it is not. Reads
/// only.
pub fn recipe_check(run: &Path) -> Vec<Checked> {
    cells_of(run)
        .into_iter()
        .filter_map(|cell| {
            let r = read(run, &cell).filter(|r| r.approved)?;
            let (kept, kept_fallen) = checked_decision(run, &r);
            let Some(a) = &r.approved_recipe else {
                return Some(Checked {
                    cell,
                    recipe: false,
                    unknown: vec!["every field: the record has no recipe".to_owned()],
                    missing: Vec::new(),
                    kept,
                    kept_fallen,
                });
            };
            let mut missing = Vec::new();
            let mine = SentRef {
                sha256: a.candidate.clone(),
                pose: cell.clone(),
                candidate: a.candidate.clone(),
                ..SentRef::default()
            };
            if !has_picture(run, &mine) {
                missing.push(format!("the approved picture ({})", sha12(&a.candidate)));
            }
            for x in a.references.get().into_iter().flatten() {
                if !x.of_the_original() && x.from != "outside" && !has_picture(run, x) {
                    missing.push(x.words());
                }
            }
            Some(Checked {
                cell,
                recipe: true,
                unknown: a.unknown().into_iter().map(str::to_owned).collect(),
                missing,
                kept,
                kept_fallen,
            })
        })
        .collect()
}

/// Sets or clears the pruned mark on the pose's candidates `shas`, every
/// other line of `poses/CELL.candidates.jsonl` left byte for byte.
fn mark_pruned(run: &Path, cell: &str, shas: &[String], on: bool) -> Result<(), String> {
    let f = candidates_path(run, cell);
    let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut out = String::new();
    for l in text.lines() {
        match serde_json::from_str::<Value>(l) {
            Ok(mut v)
                if v["sha256"]
                    .as_str()
                    .is_some_and(|s| shas.iter().any(|x| x == s)) =>
            {
                if on {
                    v["pruned"] = json!(true);
                } else if let Some(o) = v.as_object_mut() {
                    o.remove("pruned");
                }
                record_format::stamp(Kind::PoseCandidate, &mut v);
                out.push_str(&v.to_string());
            }
            _ => out.push_str(l),
        }
        out.push('\n');
    }
    // Whole or not at all: a reader never sees half a file.
    let tmp = f.with_extension("jsonl.pruning");
    fs::write(&tmp, out).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &f).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// One candidate a prune takes away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gone {
    pub cell: String,
    pub sha256: String,
    pub round: u32,
    /// Its picture's size, 0 when the file was gone already.
    pub bytes: u64,
}

/// An older candidate a prune leaves because something uses its picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InUse {
    pub cell: String,
    pub sha256: String,
    pub round: u32,
    pub why: String,
}

/// What a prune takes and leaves ([`prune`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Prune {
    /// The candidates whose pictures go, in the poses' order, oldest first.
    pub goes: Vec<Gone>,
    /// Their pictures' bytes together.
    pub bytes: u64,
    /// The older candidates left because their picture is in use.
    pub in_use: Vec<InUse>,
    /// How many approved poses were looked at.
    pub approved: usize,
    /// Whether anything was written (false: a list only).
    pub written: bool,
}

fn file_sha(f: &Path) -> Option<String> {
    use sha2::Digest as _;
    let bytes = fs::read(f).ok()?;
    Some(
        sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

/// The picture a pose gives as another's `@look`: its record's picked
/// candidate, else its last.
fn picked_or_last(run: &Path, cell: &str) -> Option<String> {
    read(run, cell)
        .map(|r| r.picked)
        .filter(|p| !p.is_empty())
        .or_else(|| candidates(run, cell).pop().map(|c| c.sha256))
}

/// The candidate of `look` that was its picture when a call made at `at_ms`
/// sent it as `@look`, as near as the run records it: the newest made by
/// then whose bytes the run kept as a reference a call sent
/// (`RUN/kept/SHA.png`), else the newest made by then. None when the time
/// isn't known.
fn look_then(run: &Path, look: &str, at_ms: u64) -> Option<String> {
    if at_ms == 0 {
        return None;
    }
    let by_then: Vec<Candidate> = candidates(run, look)
        .into_iter()
        .filter(|c| c.made_ms <= at_ms && !c.pruned)
        .collect();
    let sent = |c: &&Candidate| {
        run.join("kept")
            .join(format!("{}.png", safe(&c.sha256)))
            .is_file()
    };
    by_then
        .iter()
        .rev()
        .find(sent)
        .or(by_then.last())
        .map(|c| c.sha256.clone())
}

/// The candidates' pictures something uses as a reference, each (pose,
/// sha256) with why: the picture a pose's look resolves to now
/// ([`look_of`]), and for an approved pose whose approved picture was made
/// with a look, the picture that look was then ([`look_then`]).
fn pictures_in_use(
    run: &Path,
    cells: &[String],
) -> std::collections::BTreeMap<(String, String), String> {
    let mut out = std::collections::BTreeMap::new();
    for c in cells {
        // The pictures the pose's approved recipe names as candidates:
        // the look it was made with and its own earlier picture, by the
        // sha256 the recipe recorded (GitHub issue 114).
        let recorded: Vec<SentRef> = read(run, c)
            .filter(|r| r.approved)
            .and_then(|r| r.approved_recipe)
            .and_then(|a| a.references.get().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|x| !x.candidate.is_empty())
            .collect();
        for x in &recorded {
            out.entry((x.pose.clone(), x.candidate.clone()))
                .or_insert_with(|| match x.from.as_str() {
                    "own" => {
                        format!("the earlier picture {c}'s approved one was made with as @own")
                    }
                    _ => format!("the look {c}'s approved picture was made with"),
                });
        }
        // The pose's own picked picture, sent as `@own` at its next call.
        if own_on(run, c)
            && let Some(sha) = read(run, c).map(|r| r.picked).filter(|p| !p.is_empty())
        {
            out.entry((c.clone(), sha))
                .or_insert_with(|| format!("{c} sends it as @own"));
        }
        let Some(l) = look_of(run, c) else {
            continue;
        };
        if let Some(sha) = picked_or_last(run, &l) {
            out.entry((l.clone(), sha))
                .or_insert_with(|| format!("{c}'s look"));
        }
        // The recipe says which candidate the look was: nothing to work out.
        if recorded.iter().any(|x| x.from == "look") {
            continue;
        }
        let Some(r) = read(run, c).filter(|r| r.approved) else {
            continue;
        };
        let line = candidates(run, c)
            .into_iter()
            .find(|x| x.sha256 == r.picked);
        let refs = if r.approved_refs.is_empty() {
            line.as_ref().map(|x| x.refs.clone()).unwrap_or_default()
        } else {
            r.approved_refs.clone()
        };
        if refs.iter().any(|t| t == "look")
            && let Some(sha) = look_then(run, &l, line.map_or(0, |x| x.made_ms))
        {
            out.entry((l, sha))
                .or_insert_with(|| format!("the look {c}'s approved picture was made with"));
        }
    }
    out
}

/// Takes away a theme run's old candidates (`gp theme pose prune`; GitHub
/// issue 113): for each approved pose, the pictures of the candidates made
/// before its approved one. With `write` each picture
/// (`poses/CELL/SHA.png`) is removed and its line in
/// `poses/CELL.candidates.jsonl` stays, marked `"pruned": true`, so the
/// words every round sent are still on record; without it nothing is
/// written and the reply lists what would go.
///
/// Left as they are: the approved candidate and every candidate made after
/// it; the newest `keep` of the older ones; a picture another pose's look
/// resolves to, or was when that pose's approved picture was made
/// ([`pictures_in_use`]); a candidate whose bytes a file in the run's
/// `refs/` holds (a face or an extra reference copied from it); and every
/// candidate of a pose that isn't approved, a layer's draft tried on one
/// among them, since a try is made only on an open pose. The run's
/// `ledger.jsonl` and its `kept/` folder are never touched, so what was
/// paid stays on record and a call can still be replayed.
pub fn prune(run: &Path, keep: usize, write: bool) -> Result<Prune, String> {
    let cells = cells_of(run);
    let used = pictures_in_use(run, &cells);
    // The run's reference files by their bytes' sha256.
    let mut copies = std::collections::BTreeMap::new();
    for e in fs::read_dir(run.join("refs"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let (true, Some(sha)) = (e.path().is_file(), file_sha(&e.path())) {
            copies
                .entry(sha)
                .or_insert_with(|| e.file_name().to_string_lossy().into_owned());
        }
    }
    let mut out = Prune {
        written: write,
        ..Prune::default()
    };
    for cell in &cells {
        let Some(r) = read(run, cell).filter(|r| r.approved && !r.picked.is_empty()) else {
            continue;
        };
        let cands = candidates(run, cell);
        // A pose whose approved candidate isn't among its lines keeps all.
        let Some(at) = cands.iter().position(|c| c.sha256 == r.picked) else {
            continue;
        };
        out.approved += 1;
        let older: Vec<&Candidate> = cands[..at].iter().filter(|c| !c.pruned).collect();
        let mut gone = Vec::new();
        for c in &older[..older.len().saturating_sub(keep)] {
            let why = used
                .get(&(cell.clone(), c.sha256.clone()))
                .cloned()
                .or_else(|| {
                    copies
                        .get(&c.sha256)
                        .map(|n| format!("refs/{n} is a copy of it"))
                });
            if let Some(why) = why {
                out.in_use.push(InUse {
                    cell: cell.clone(),
                    sha256: c.sha256.clone(),
                    round: c.round,
                    why,
                });
                continue;
            }
            let bytes = fs::metadata(picture(run, cell, &c.sha256)).map_or(0, |m| m.len());
            out.bytes += bytes;
            out.goes.push(Gone {
                cell: cell.clone(),
                sha256: c.sha256.clone(),
                round: c.round,
                bytes,
            });
            gone.push(c.sha256.clone());
        }
        if !write || gone.is_empty() {
            continue;
        }
        // The mark first: a line marked with its picture still there is a
        // leftover file, the other way round a candidate with no picture.
        mark_pruned(run, cell, &gone, true)?;
        for sha in &gone {
            let f = picture(run, cell, sha);
            match fs::remove_file(&f) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("removing {}: {e}", f.display())),
            }
        }
    }
    Ok(out)
}

/// The cells of a sheets folder's `sheets.json`, as JSON.
fn sheet_cells(sheets: &Path) -> Vec<Value> {
    let v: Value = fs::read_to_string(real(&sheets.join("sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    v["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten().cloned())
        .collect()
}

/// The other cells of the sheets folder that show the same character as
/// `cell`, as the pose editor groups a sprite's poses: the cells of its
/// cast member where the cells name theirs; else those whose pose words
/// start with the same name (the words before their first colon, shared by
/// two cells or more); else those of its label, or of its slot when it has
/// no label.
pub fn same_character(sheets: &Path, cell: &str) -> Vec<String> {
    let cells = sheet_cells(sheets);
    let name = |c: &Value| -> String {
        let w = c["pose"].as_str().unwrap_or("");
        match w.find(':') {
            Some(i) if i > 0 && i < 90 => w[..i].to_owned(),
            _ => String::new(),
        }
    };
    let key = |c: &Value| -> String {
        if let Some(m) = c["member"].as_str().filter(|m| !m.is_empty()) {
            return format!("member:{m}");
        }
        let n = name(c);
        if !n.is_empty() && cells.iter().filter(|x| name(x) == n).count() > 1 {
            return format!("name:{n}");
        }
        let label = c["label"].as_str().unwrap_or("");
        if label.is_empty() {
            format!("slot:{}", c["slot"].as_str().unwrap_or("other"))
        } else {
            format!("label:{label}")
        }
    };
    let Some(mine) = cells.iter().find(|c| c["cell"] == cell).map(key) else {
        return Vec::new();
    };
    cells
        .iter()
        .filter(|c| c["cell"] != cell && key(c) == mine)
        .filter_map(|c| c["cell"].as_str().map(str::to_owned))
        .collect()
}

/// The pose sentence `gp theme generate --enhance` writes for a cell from
/// its pose words in the sheets folder, when it has any.
pub fn cell_pose_sentence(sheets: &Path, cell: &str) -> Option<String> {
    let cells = sheet_cells(sheets);
    let c = cells.iter().find(|c| c["cell"] == cell)?;
    let pose = c["pose"]
        .as_str()?
        .trim()
        .trim_end_matches(", the whole figure in one picture");
    (!pose.is_empty()).then(|| format!("{POSE_SLOT}, as in @orig: {pose}."))
}

/// The newest approved pose among `cells` that has a prompt: by when it
/// was approved, or, for one approved before that was kept, when its
/// record was last written.
pub fn newest_approved(run: &Path, cells: &[String]) -> Option<Record> {
    cells
        .iter()
        .filter_map(|c| read(run, c))
        .filter(|r| r.approved && !r.prompt.trim().is_empty())
        .max_by_key(|r| {
            if r.approved_ms > 0 {
                r.approved_ms
            } else {
                fs::metadata(record_path(run, &r.cell))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as u64)
            }
        })
}

/// What a worker's call for a pose sends, held to the character's approved
/// prompt (GitHub issue 91; the owner, 2026-11-30: a new pose of a
/// character copies its approved poses' prompt nearly verbatim, and only
/// the pose sentence changes). `same` is the other cells of the pose's
/// character ([`same_character`]) and `made` the prompt the call would
/// send without this rule: only its pose sentence is read, unless it is
/// the worker's own `whole` prompt (`--enhance-words`). `add` is a line
/// the worker adds (`--enhance-add`).
///
/// - No approved pose of the character with a prompt, a pose of a kept
///   character record (its shared words are held by that record), or a
///   prompt the person set in the pose editor and nobody changed since:
///   `Ok(None)`, the call is as it was.
/// - A record's prompt, a `whole` prompt or an `add` that differs from the
///   approved prompt outside the pose sentence: refused, each differing
///   sentence listed.
/// - Else the prompt to send, which is the approved one with only the
///   pose sentence changed; with `keep` the pose's record takes it and
///   names the approved pose it copies.
pub fn worker_prompt(
    run: &Path,
    cell: &str,
    same: &[String],
    made: &str,
    whole: bool,
    add: Option<&str>,
    keep: bool,
) -> Result<Option<String>, String> {
    if character_of(run, cell).is_some() {
        return Ok(None);
    }
    let Some(from) = newest_approved(run, same) else {
        return Ok(None);
    };
    let rec = read(run, cell).filter(|r| !r.prompt.trim().is_empty());
    if let Some(r) = &rec
        && r.person_sha256 == sha_of(&r.prompt)
    {
        return Ok(None);
    }
    let prompt = match &rec {
        Some(r) => r.prompt.clone(),
        None if whole => made.to_owned(),
        // Neither marks its pose sentence: the call's own words, held to
        // the approved ones but for one sentence.
        None if pose_sentence(made).is_none() && pose_sentence(&from.prompt).is_none() => {
            made.to_owned()
        }
        None => {
            let p = with_pose_sentence(&from.prompt, pose_sentence(made));
            match add.map(str::trim).filter(|l| !l.is_empty()) {
                Some(l) => format!("{p} {l}"),
                None => p,
            }
        }
    };
    let out = outside_slot(&from.prompt, &prompt);
    if !out.is_empty() {
        return Err(format!(
            "{cell} shows the same character as {a}, which is approved, so its prompt is {a}'s approved prompt with only the pose sentence (the one that begins \"{POSE_SLOT}\") changed. This one differs outside that sentence:\n  {}\nStart from {a}'s prompt ({}), change the pose sentence alone and run again; --enhance-add and --enhance-words add words outside it. The person may change any word in the pose editor, and a prompt they set there is kept",
            out.lines().join("\n  "),
            record_path(run, &from.cell).display(),
            a = from.cell,
        ));
    }
    if keep {
        let mut r = rec.unwrap_or_else(|| seeded(run, cell));
        r.prompt.clone_from(&prompt);
        r.copied_from.clone_from(&from.cell);
        r.copied_sha256 = sha_of(&from.prompt);
        r.person_sha256.clear();
        write(run, &r)?;
    }
    Ok(Some(prompt))
}

/// Marks the pose's prompt as the person's own, set in the pose editor:
/// no worker's call is held to the approved prompt for it while it stays
/// as it is. `same` is the other cells of its character: where the prompt
/// is still an approved one's with only the pose sentence changed, the
/// record keeps which; else it copies none.
pub fn by_person(run: &Path, cell: &str, same: &[String]) -> Result<(), String> {
    let Some(mut r) = read(run, cell) else {
        return Ok(());
    };
    r.person_sha256 = sha_of(&r.prompt);
    match newest_approved(run, same).filter(|a| outside_slot(&a.prompt, &r.prompt).is_empty()) {
        Some(a) => {
            r.copied_sha256 = sha_of(&a.prompt);
            r.copied_from = a.cell;
        }
        None => {
            r.copied_from.clear();
            r.copied_sha256.clear();
        }
    }
    write(run, &r)
}

/// Takes out of the pose's kept words each sentence that names one of the
/// references `tags` (a reference taken off in the pose editor): out of
/// its pose line for a character's pose, whose other words are its
/// character's, else out of its prompt. The sentences taken out. Refused
/// for an approved pose and where nothing would be left; a prompt the
/// person set stays theirs.
pub fn remove_tag_sentences(
    run: &Path,
    cell: &str,
    tags: &[String],
) -> Result<Vec<String>, String> {
    // A pose with no record yet has its last call's words, as the editor
    // shows them.
    let mut r = read(run, cell).unwrap_or_else(|| {
        let mut r = seeded(run, cell);
        r.prompt = candidates(run, cell)
            .pop()
            .map(|c| c.prompt)
            .unwrap_or_default();
        r
    });
    if r.prompt.trim().is_empty() {
        return Err(format!(
            "{cell} has no prompt kept yet to take a sentence out of"
        ));
    }
    if r.approved {
        return Err(format!("{cell} is approved, so locked: UNLOCK it first"));
    }
    let character = character_of(run, cell);
    let was = if character.is_some() {
        r.pose_line.clone()
    } else {
        r.prompt.clone()
    };
    let mut now = was.clone();
    let mut gone = Vec::new();
    for t in tags {
        let (rest, g) = without_tag(&now, t);
        now = rest;
        gone.extend(g);
    }
    if gone.is_empty() {
        return Ok(gone);
    }
    if now.trim().is_empty() {
        return Err(format!(
            "{cell}: taking those sentences out would leave no words; change them by hand"
        ));
    }
    let mine = r.person_sha256 == sha_of(&r.prompt);
    match character {
        Some(c) => {
            r.pose_line = now;
            r.prompt = c.prompt(cell, &r.pose_line);
        }
        None => r.prompt = now,
    }
    if mine {
        r.person_sha256 = sha_of(&r.prompt);
    }
    write(run, &r)?;
    Ok(gone)
}

/// One sentence of a pose's kept prompt with how many of the run's poses
/// send the same sentence (GitHub issue 95, landing 2): what the person
/// would change in every pose at once, were it kept once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub text: String,
    /// The poses of the run whose prompt has the sentence, this one among
    /// them, of `of` poses that have a prompt.
    pub poses: usize,
    pub of: usize,
    /// The same among the poses of this pose's character.
    pub character: usize,
    pub of_character: usize,
    /// The words the page shows beside the sentence.
    pub mark: String,
}

/// The prompt a pose keeps: its character's words and its pose line, its
/// record's prompt, or its last call's.
fn kept_prompt(run: &Path, cell: &str) -> String {
    next_prompt(run, cell)
        .or_else(|| candidates(run, cell).pop().map(|c| c.prompt))
        .unwrap_or_default()
}

/// Each sentence of the pose's kept prompt, marked by how many poses share
/// it: "in all N poses", "in all of this character's (K poses)", "in M of N
/// poses" or "this pose only", the first that holds. Two sentences are the
/// same with each run of space as one. The poses are the cells of the run's
/// sheets that have a prompt, and the character's are [`same_character`]'s
/// with the pose itself; a character of one pose gets no character mark.
pub fn sentence_marks(run: &Path, cell: &str) -> Vec<Mark> {
    let mine = kept_prompt(run, cell);
    if mine.trim().is_empty() {
        return Vec::new();
    }
    let sheets = run.join("sheets");
    let same = same_character(&sheets, cell);
    // Every other pose's sentences, and whether it is of this character.
    let others: Vec<(bool, std::collections::HashSet<String>)> = sheet_cells(&sheets)
        .iter()
        .filter_map(|c| c["cell"].as_str())
        .filter(|c| *c != cell)
        .filter_map(|c| {
            let p = kept_prompt(run, c);
            (!p.trim().is_empty()).then(|| {
                (
                    same.iter().any(|s| s == c),
                    sentences(&p).into_iter().map(plain).collect(),
                )
            })
        })
        .collect();
    let of = others.len() + 1;
    let of_character = others.iter().filter(|(s, _)| *s).count() + 1;
    sentences(&mine)
        .into_iter()
        .map(|text| {
            let key = plain(text);
            let poses = others.iter().filter(|(_, set)| set.contains(&key)).count() + 1;
            let character = others
                .iter()
                .filter(|(s, set)| *s && set.contains(&key))
                .count()
                + 1;
            let mark = if of > 1 && poses == of {
                format!("in all {of} poses")
            } else if of_character > 1 && character == of_character {
                format!("in all of this character's ({of_character} poses)")
            } else if poses > 1 {
                format!("in {poses} of {of} poses")
            } else {
                "this pose only".to_owned()
            };
            Mark {
                text: text.to_owned(),
                poses,
                of,
                character,
                of_character,
                mark,
            }
        })
        .collect()
}

/// The cells of the run's sheets (`RUN/sheets/sheets.json`), each with
/// its slot and label, whether it is approved and how many candidates it
/// has.
pub fn list(run: &Path) -> Value {
    let sheets: Value = fs::read_to_string(real(&run.join("sheets").join("sheets.json")))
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
///
/// A home with no run folder of the theme is made from the theme's source
/// first ([`seed_home`]), and the reply says so once, as `seeded`.
pub fn show_tool(config: &Config, a: PoseArgs) -> Result<Reply, String> {
    let seeded = seed_home_of(&config.home, config.games.as_deref(), &a.game, &a.theme);
    let run = run_dir(&config.home, &a.game, &a.theme);
    let mut v = show(&run, &a.cell);
    if let Some(s) = seeded {
        v["seeded"] = json!(s.words());
    }
    Ok(Reply::ok(v))
}

/// The MCP tool `pose_approve`. It approves in the home's run folder and
/// raises no card, so the reply says where the change is (`home_only`).
pub fn approve_tool(config: &Config, a: PoseArgs) -> Result<Reply, String> {
    let seeded = seed_home_of(&config.home, config.games.as_deref(), &a.game, &a.theme);
    let run = run_dir(&config.home, &a.game, &a.theme);
    let before = fs::read(record_path(&run, &a.cell)).ok();
    approve(&run, &a.cell, a.sha256.as_deref())?;
    let mut v = show(&run, &a.cell);
    if fs::read(record_path(&run, &a.cell)).ok() != before {
        v[if linked_source(&run).is_some() {
            "in_source"
        } else {
            "home_only"
        }] = json!(match linked_source(&run) {
            Some(src) => format!(
                "Written in the theme's source, {}: a commit of the games checkout lands it.",
                src.display()
            ),
            None => home_only_approval_words(&a.game, &a.theme),
        });
    }
    if let Some(s) = seeded {
        v["seeded"] = json!(s.words());
    }
    Ok(Reply::ok(v))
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

    /// GitHub issue 141: which files of a run are text the theme's source
    /// keeps. No picture is, in any folder, and nothing that is cut from
    /// a ROM or sent to a service: such a path is the home's whatever a
    /// writer asks, so no writer can put one under the source folder.
    #[test]
    fn only_text_of_a_run_is_the_sources_and_never_a_picture_or_what_a_rom_gives() {
        for rel in [
            "ledger.jsonl",
            "ledger-2026-11.jsonl",
            "ledger-2026-11-b.jsonl",
            "plan.json",
            "estimate.txt",
            "prompts/theme.toml",
            "prompts/history.jsonl",
            "prompts/scenes/yard.toml",
            "prompts/characters/baker.toml",
            "style/chalk.toml",
            "sheets/sheets.json",
            "sheets/make-again.json",
            "poses/R01.toml",
            "poses/R01.candidates.jsonl",
            "poses/R01.refs.json",
            "poses/enhance.json",
            "poses/characters/baker.toml",
            "poses/R01/frame.json",
        ] {
            assert!(committed(rel), "{rel} is the source's");
        }
        let sha = "ab".repeat(32);
        for rel in [
            // What a ROM gives: the original's frame, its outline, the
            // pieces and sheets cut from it, the originals of room pieces.
            "poses/R01/original.png".to_owned(),
            "poses/R01/outline.png".to_owned(),
            "poses/R01.origs.jsonl".to_owned(),
            format!("kept/{sha}.png"),
            "pieces/R01.png".to_owned(),
            "pieces/R01.outline.png".to_owned(),
            "pieces/R01.bank0.png".to_owned(),
            "sheets/sheet-01.png".to_owned(),
            "sheets/cells/R01.png".to_owned(),
            "element-originals/pieces/yard/crate.png".to_owned(),
            "element-originals/pieces/yard/orig-crate.json".to_owned(),
            "elements/crate/orig-orig.png".to_owned(),
            "elements/crate/outline-outline.png".to_owned(),
            // What is sent to a service and what it answers.
            "requests/enhance_R01-a0.json".to_owned(),
            "sheets/sheet-01.gen4_image.txt".to_owned(),
            // A candidate's picture, a reference's, a look's.
            format!("poses/R01/{sha}.png"),
            "poses/R01/ref-R03.png".to_owned(),
            "refs/face.png".to_owned(),
            "free/break.png".to_owned(),
            // Scratch.
            "poses/R01.making.json".to_owned(),
            "prompts/drafts.json".to_owned(),
            "run.lock".to_owned(),
            "remakes/1.lock".to_owned(),
            SOURCE_LINK.to_owned(),
            ".DS_Store".to_owned(),
            "poses/.hidden.toml".to_owned(),
            "new.json".to_owned(),
        ] {
            assert!(!committed(&rel), "{rel} is the home's");
        }
        // No picture, whatever folder a writer names: the folders the
        // source's text is in included.
        for dir in [
            "",
            "poses/",
            "poses/R01/",
            "prompts/",
            "style/",
            "sheets/",
            "prompts/scenes/",
        ] {
            for ext in ["png", "PNG", "jpg", "jpeg", "gif", "webp", "bmp"] {
                assert!(!committed(&format!("{dir}x.{ext}")), "{dir}x.{ext}");
            }
        }
        // So a linked run turns no such path to the source.
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(&d.path().join("home"), "hilltop", "chalk");
        let source = source_run(&d.path().join("games/hilltop/themes/chalk-src"));
        link_source(&run, &source).unwrap();
        for p in [
            original_path(&run, "R01"),
            picture(&run, "R01", &sha),
            run.join("kept").join(format!("{sha}.png")),
            run.join("pieces/R01.png"),
            run.join("sheets/sheet-01.png"),
            run.join("element-originals/pieces/yard/crate.png"),
            run.join("requests/enhance_R01-a0.json"),
        ] {
            assert!(real(&p).starts_with(&run), "{}", p.display());
            assert!(!real(&p).starts_with(&source), "{}", p.display());
        }
        assert!(real_dir(&run.join("pieces")).starts_with(&run));
        assert!(real_dir(&run.join("poses/R01")).starts_with(&run));
        assert!(real_dir(&run).starts_with(&run));
    }

    /// GitHub issue 141: a home's run folder linked to the pose run its
    /// theme's source keeps has one copy of the run's text, in the
    /// source, and the pictures in the home. A record, a candidate's
    /// line, a pose's references, a character's words, a prompt layer and
    /// its history, the ledger and a frame are written and read there;
    /// the candidate's picture and the original's are the home's. After
    /// it all the home holds no file that is the source's, and the source
    /// none that is the home's. A run that is not linked keeps all of it
    /// in its own folder, as before.
    #[test]
    fn a_linked_run_keeps_its_text_in_the_source_and_its_pictures_in_the_home() {
        fn below(dir: &Path) -> Vec<String> {
            files_below(dir)
        }
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(&d.path().join("home"), "hilltop", "chalk");
        let source = source_run(&d.path().join("games/hilltop/themes/chalk-src"));
        assert_eq!(linked_source(&run), None);
        link_source(&run, &source).unwrap();
        assert_eq!(linked_source(&run), Some(source.clone()));
        // One inside the other is refused.
        assert!(link_source(&run, &run.join("pose-run")).is_err());

        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        let c = add_candidate(&run, "R01", &pic, &made("draw him")).unwrap();
        let mut r = read(&run, "R01").unwrap_or_else(|| Record {
            cell: "R01".into(),
            ..Record::default()
        });
        r.cell = "R01".into();
        r.prompt = "draw him".into();
        write(&run, &r).unwrap();
        fs::write(refs_path(&run, "R01"), r#"{"look": "R03"}"#).unwrap();
        write_character(
            &run,
            &Character {
                name: "baker".into(),
                description: "A baker in a white hat.".into(),
                ..Character::default()
            },
        )
        .unwrap();
        crate::layers::save(&run, "global", "Chalk on slate.", "person").unwrap();
        let ledger = ledger_file(&run);
        fs::write(&ledger, "{\"event\":\"submitting\"}\n").unwrap();
        let frame = frame_path(&run, "R01");
        fs::create_dir_all(frame.parent().unwrap()).unwrap();
        fs::write(&frame, "{}").unwrap();
        let orig = original_path(&run, "R01");
        fs::create_dir_all(orig.parent().unwrap()).unwrap();
        fs::write(&orig, b"the game's own").unwrap();

        // Read back through the run folder's name.
        assert_eq!(read(&run, "R01").unwrap().prompt, "draw him");
        assert_eq!(candidates(&run, "R01").len(), 1);
        assert_eq!(look_of(&run, "R01").as_deref(), Some("R03"));
        assert_eq!(characters(&run).len(), 1);
        assert_eq!(
            crate::layers::read(&run).unwrap().theme.global,
            "Chalk on slate."
        );
        assert_eq!(crate::layers::history(&run, None).len(), 1);
        assert_eq!(ledger_names(&run), ["ledger.jsonl"]);
        assert!(ledger_text(&run).contains("submitting"));
        assert!(cells_of(&run).contains(&"R01".to_owned()));
        assert!(picture(&run, "R01", &c.sha256).is_file());

        // Where each file is.
        for rel in [
            "poses/R01.toml",
            "poses/R01.candidates.jsonl",
            "poses/R01.refs.json",
            "poses/characters/baker.toml",
            "poses/R01/frame.json",
            "prompts/theme.toml",
            "prompts/history.jsonl",
            "ledger.jsonl",
        ] {
            assert!(source.join(rel).is_file(), "{rel} is in the source");
            assert!(!run.join(rel).exists(), "{rel} is not in the home");
        }
        assert!(run.join("poses/R01/original.png").is_file());
        assert!(run.join(format!("poses/R01/{}.png", c.sha256)).is_file());
        // Nothing of the one kind in the other's place.
        for rel in below(&run) {
            assert!(
                !committed(&rel),
                "the home holds {rel}, which is the source's"
            );
        }
        for rel in below(&source) {
            assert!(
                committed(&rel),
                "the source holds {rel}, which is the home's"
            );
        }

        // A run that is not linked keeps all of it in its own folder.
        let plain = run_dir(&d.path().join("other"), "hilltop", "chalk");
        add_candidate(&plain, "R01", &pic, &made("draw him")).unwrap();
        crate::layers::save(&plain, "global", "Chalk on slate.", "person").unwrap();
        assert!(plain.join("poses/R01.candidates.jsonl").is_file());
        assert!(plain.join("prompts/theme.toml").is_file());
        assert_eq!(
            real(&plain.join("poses/R01.toml")),
            plain.join("poses/R01.toml")
        );
    }

    /// GitHub issue 177: the one reference rule. A character's look pose
    /// sends @orig and @outline, every other pose @look too; more is no
    /// breach, and a refusal names what lacks with the rule's sentence.
    #[test]
    fn the_reference_rule_names_what_a_call_lacks() {
        let t = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(rule_refs(false), t(&["orig", "outline"]));
        assert_eq!(rule_refs(true), t(&["orig", "outline", "look"]));
        assert!(check_reference_rule("Y01", &t(&["orig", "outline"]), false).is_ok());
        assert!(
            check_reference_rule("Y02", &t(&["orig", "outline", "look", "face"]), true).is_ok()
        );
        let e = check_reference_rule("Y02", &t(&["orig"]), true).unwrap_err();
        assert!(
            e.starts_with("Y02: its call would send @orig, without @outline and @look. "),
            "{e}"
        );
        assert!(e.contains(REFERENCE_RULE), "{e}");
        // A pose of no character is held to no rule.
        let d = tempfile::tempdir().unwrap();
        assert!(check_pose_reference_rule(d.path(), "Y01", &[]).is_ok());
    }

    /// GitHub issue 177: both skills quote the reference rule as the code
    /// says it, word for word.
    #[test]
    fn both_skills_quote_the_reference_rule() {
        for skill in ["character-poses", "theme-generation"] {
            let f = format!(
                "{}/../../skills/{skill}/SKILL.md",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = fs::read_to_string(&f).unwrap();
            assert!(
                text.contains(&format!("> {REFERENCE_RULE}")),
                "{skill} does not quote the rule"
            );
        }
    }

    /// GitHub issue 177: a paid call that made no picture is a line of its
    /// pose's candidates with its outcome, code and reason, written once;
    /// it is no candidate to pick.
    #[test]
    fn a_call_with_no_picture_is_a_line_and_no_candidate() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        let u = Unmade {
            call: "enhance:R01@ab".into(),
            task: "t1".into(),
            model: "seedream5.5".into(),
            code: "INPUT_PREPROCESSING.SAFETY.TEXT".into(),
            reason: "Text prompt did not pass moderation check".into(),
            ..Unmade::default()
        };
        assert!(add_unmade(run, "R01", &u).unwrap());
        assert!(!add_unmade(run, "R01", &u).unwrap());
        let lines = call_lines(run, "R01");
        assert_eq!(lines.len(), 1);
        assert_eq!(
            (lines[0].outcome.as_str(), lines[0].origin.as_str()),
            ("refused", "generate")
        );
        assert!(candidates(run, "R01").is_empty());
        assert_eq!(unmade_outcome("INTERNAL"), OUTCOME_FAILED);
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        let sent = Sent {
            call: "enhance:R01@cd".into(),
            attempt: 1,
            origin: "make".into(),
            ..Sent::default()
        };
        let c = add_candidate_sent(run, "R01", &pic, &made("draw him"), Some(&sent)).unwrap();
        assert_eq!(
            (c.outcome.as_str(), c.origin.as_str(), c.attempt),
            ("made", "make", 1)
        );
        assert_eq!(candidates(run, "R01").len(), 1);
    }

    /// GitHub issue 141: a run made before runs were linked is moved once.
    /// Its text is copied into the source, with the picture a person
    /// picked as kept/SHA.png, and the home's copies stay where they are,
    /// listed as unused; the other pictures stay home. A file of
    /// lines the home has more of replaces the source's shorter one; a
    /// file the same in both leaves the source's alone. With a file that
    /// differs any other way nothing at all is written, and it is named.
    /// A dry run writes nothing, and a second move does nothing.
    #[test]
    fn an_older_runs_text_is_moved_into_the_source_once_and_a_file_that_differs_stops_it() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(&d.path().join("home"), "hilltop", "chalk");
        let source = source_run(&d.path().join("games/hilltop/themes/chalk-src"));
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        let c = add_candidate(&run, "R01", &pic, &made("draw him")).unwrap();
        write(
            &run,
            &Record {
                cell: "R01".into(),
                prompt: "draw him".into(),
                picked: c.sha256.clone(),
                ..Record::default()
            },
        )
        .unwrap();
        fs::write(run.join("ledger.jsonl"), "{\"call\":1}\n{\"call\":2}\n").unwrap();
        fs::write(run.join("plan.json"), "{}").unwrap();
        fs::create_dir_all(source.join("poses")).unwrap();
        fs::write(source.join("ledger.jsonl"), "{\"call\":1}\n").unwrap();
        fs::write(source.join("plan.json"), "{}").unwrap();
        // A record that differs stops everything.
        fs::write(
            source.join("poses/R01.toml"),
            "cell = \"R01\"\nprompt = \"other\"\n",
        )
        .unwrap();
        let m = move_to_source(&run, &source, true).unwrap();
        assert!(!m.written && m.differs.len() == 1, "{m:?}");
        assert!(m.differs[0].starts_with("poses/R01.toml: "), "{m:?}");
        assert!(m.words().contains("Nothing was written"), "{}", m.words());
        assert!(run.join("poses/R01.toml").is_file() && linked_source(&run).is_none());
        assert_eq!(
            fs::read_to_string(source.join("ledger.jsonl")).unwrap(),
            "{\"call\":1}\n"
        );
        // Lines each side has that the other lacks stop it too.
        fs::remove_file(source.join("poses/R01.toml")).unwrap();
        fs::write(source.join("ledger.jsonl"), "{\"call\":9}\n").unwrap();
        let m = move_to_source(&run, &source, true).unwrap();
        assert!(
            !m.written && m.differs[0].contains("each have lines"),
            "{m:?}"
        );
        fs::write(source.join("ledger.jsonl"), "{\"call\":1}\n").unwrap();
        // A dry run says what it would do and writes nothing.
        let dry = move_to_source(&run, &source, false).unwrap();
        assert!(!dry.written && dry.differs.is_empty());
        assert_eq!(dry.moved, ["poses/R01.candidates.jsonl", "poses/R01.toml"]);
        assert_eq!(dry.grown, ["ledger.jsonl"]);
        assert_eq!(dry.dropped, ["plan.json"]);
        assert_eq!(dry.pictures, [c.sha256.clone()]);
        assert_eq!(
            dry.unused,
            [
                "ledger.jsonl",
                "plan.json",
                "poses/R01.candidates.jsonl",
                "poses/R01.toml"
            ]
        );
        assert!(run.join("plan.json").is_file() && linked_source(&run).is_none());
        assert!(!source.join("kept").exists());
        // The move.
        let m = move_to_source(&run, &source, true).unwrap();
        assert!(m.written, "{m:?}");
        assert_eq!(
            (&m.moved, &m.grown, &m.dropped),
            (&dry.moved, &dry.grown, &dry.dropped)
        );
        assert_eq!(linked_source(&run), Some(source.clone()));
        assert_eq!(
            fs::read_to_string(source.join("ledger.jsonl")).unwrap(),
            "{\"call\":1}\n{\"call\":2}\n"
        );
        assert_eq!(read(&run, "R01").unwrap().prompt, "draw him");
        assert_eq!(candidates(&run, "R01").len(), 1);
        assert!(picture(&run, "R01", &c.sha256).is_file());
        assert_eq!(
            file_sha(&source.join("kept").join(format!("{}.png", c.sha256))),
            Some(c.sha256.clone())
        );
        // The home's copies are left, each one listed as unused.
        for rel in files_below(&run) {
            assert!(
                !committed(&rel) || m.unused.contains(&rel),
                "the home holds {rel}, not listed"
            );
        }
        for rel in files_below(&source) {
            assert!(
                committed(&rel) || rel.starts_with("kept/"),
                "the source holds {rel}"
            );
        }
        // Once.
        let again = move_to_source(&run, &source, true).unwrap();
        assert!(!again.written && again.moved.is_empty());
    }

    /// GitHub issue 101: the decision that an approved pose's picture
    /// stays is written into its record with who, the day, why, the
    /// approved picture and what it was decided against (its look's
    /// picked picture and its layers' words), and reads back. Several
    /// poses are checked before any is written: one that is not approved,
    /// one with no record or one named twice refuses them all. The
    /// decision stands only while what it names is so: it falls when the
    /// look's pose picks another picture, when a layer's words change and
    /// when the pose is approved with another picture, each said. It can
    /// be taken back.
    #[test]
    fn a_poses_kept_decision_is_written_with_what_it_was_made_against_and_stands_while_that_is_so()
    {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        crate::layers::save(&run, "global", "Chalk on slate.", "person").unwrap();
        let words = sha_of("Chalk on slate.");
        let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        let approved = |cell: &str, picked: &str, on: bool| {
            let r = Record {
                cell: cell.to_owned(),
                picked: picked.to_owned(),
                approved: on,
                approved_recipe: on.then(|| ApprovedRecipe {
                    candidate: picked.to_owned(),
                    layers: Kept::Is(vec![crate::layers::LayerVersion {
                        layer: "global".into(),
                        sha256: sha_of("Earlier words."),
                    }]),
                    ..ApprovedRecipe::default()
                }),
                ..Record::default()
            };
            write(&run, &r).unwrap();
        };
        approved("R01", &a, true);
        approved("R02", &b, true);
        approved("R03", &c, false);
        fs::write(refs_path(&run, "R02"), r#"{"look": "R01"}"#).unwrap();
        let cells = |c: &[&str]| c.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        let keep_it = |c: &[&str], write_it: bool| {
            keep(
                &run,
                &cells(c),
                "owner",
                "2026-12-02",
                "The old one reads better.",
                write_it,
            )
        };

        // One not approved, one with no record and one named twice: all
        // are said, and nothing is written, the good pose's record too.
        let refused = keep_it(&["R02", "R03", "R09", "R02"], true).unwrap_err();
        let whys: Vec<(&str, &str)> = refused
            .iter()
            .map(|(c, w)| (c.as_str(), w.as_str()))
            .collect();
        assert_eq!(whys.len(), 3, "{whys:?}");
        assert_eq!(whys[0], ("R02", "it is named twice"));
        assert!(whys[1].0 == "R03" && whys[1].1.starts_with("it is not approved"));
        assert!(whys[2].0 == "R09" && whys[2].1.contains("keeps no record of pose R09"));
        assert_eq!(read(&run, "R02").unwrap().kept, None);
        // The arguments: a day that is none, and no why.
        let bad = keep(&run, &cells(&["R02"]), "owner", "2 Dec", "Why.", true).unwrap_err();
        assert!(bad[0].1.contains("YYYY-MM-DD"), "{bad:?}");
        let bad = keep(&run, &cells(&["R02"]), "owner", "2026-12-02", " ", true).unwrap_err();
        assert!(bad[0].1.contains("the why is empty"), "{bad:?}");

        // Without the write the decision is what would be written.
        let would = keep_it(&["R02", "R01"], false).unwrap();
        assert_eq!(would.len(), 2);
        assert_eq!(read(&run, "R02").unwrap().kept, None);
        // Written: R02 against its look R01's picked picture and the
        // global words as they are now, R01 against the words alone.
        let done = keep_it(&["R02", "R01"], true).unwrap();
        assert_eq!(done, would);
        let want = Decision {
            by: "owner".into(),
            at: "2026-12-02".into(),
            why: "The old one reads better.".into(),
            picture: b.clone(),
            look: "R01".into(),
            looks: vec![LookThen {
                pose: "R01".into(),
                picked: a.clone(),
            }],
            layers: vec![crate::layers::LayerVersion {
                layer: "global".into(),
                sha256: words.clone(),
            }],
        };
        assert_eq!(done[0].kept, want);
        let r02 = read(&run, "R02").unwrap();
        assert_eq!(r02.kept.as_ref(), Some(&want));
        assert_eq!(
            want.words(),
            "by owner on 2026-12-02: The old one reads better."
        );
        assert_eq!(
            want.against(),
            format!(
                "its look, pose R01 @ aaaaaaaaaaaa; layer global {}",
                &words[..12]
            )
        );
        let r01 = read(&run, "R01").unwrap();
        let k01 = r01.kept.clone().unwrap();
        assert_eq!((k01.look.as_str(), k01.looks.len()), ("", 0));
        assert_eq!(k01.picture, a);
        // The record's own text has the table, and nothing else changed.
        let text = fs::read_to_string(record_path(&run, "R02")).unwrap();
        assert!(text.contains("[kept]"), "{text}");
        assert_eq!(
            Record {
                kept: None,
                ..r02.clone()
            },
            {
                approved("R04", &b, true);
                Record {
                    cell: "R02".into(),
                    ..read(&run, "R04").unwrap()
                }
            }
        );
        let s = standing(&run, &r02).unwrap();
        assert!(s.stands(), "{:?}", s.fallen);
        // A decision that stands is not written over.
        let again = keep_it(&["R02"], true).unwrap_err();
        assert!(
            again[0].1.starts_with(
                "it is kept as approved already, by owner on 2026-12-02: The old one reads better."
            ),
            "{again:?}"
        );
        // recipe_check says it.
        let checked = recipe_check(&run);
        let c02 = checked.iter().find(|c| c.cell == "R02").unwrap();
        assert_eq!(c02.kept.as_deref(), Some(want.words().as_str()));
        // This run holds no picture, and a picture that is gone is
        // settled by no decision; with it there, the pose is settled.
        assert!(!c02.complete() && !c02.missing.is_empty() && !c02.settled());
        let there = Checked {
            missing: Vec::new(),
            ..c02.clone()
        };
        assert!(!there.complete() && there.settled());

        // The look's pose picks another picture: R02's decision falls,
        // and says what it was made against. R01's does too, since it is
        // about the picture R01 had.
        let mut look = read(&run, "R01").unwrap();
        look.picked = c.clone();
        write(&run, &look).unwrap();
        let s = standing(&run, &read(&run, "R02").unwrap()).unwrap();
        assert!(!s.stands() && !s.other_picture);
        assert_eq!(
            s.fallen,
            [
                "its look, pose R01, has another picked picture than when the decision was made: the decision names aaaaaaaaaaaa, now cccccccccccc"
            ]
        );
        let s = standing(&run, &read(&run, "R01").unwrap()).unwrap();
        assert!(s.other_picture);
        assert_eq!(
            s.fallen,
            [
                "it was made about the approved picture aaaaaaaaaaaa, and the pose's approved picture is now cccccccccccc"
            ]
        );
        let c02 = recipe_check(&run)
            .into_iter()
            .find(|c| c.cell == "R02")
            .unwrap();
        assert_eq!(c02.kept, None);
        assert!(!c02.settled());
        assert!(
            c02.kept_fallen.as_deref().unwrap().starts_with(
                "a decision to keep its approved picture, by owner on 2026-12-02, no longer counts: its look, pose R01, has another picked picture"
            ),
            "{:?}",
            c02.kept_fallen
        );
        // Kept again, against the new picture: it replaces the one that
        // fell, and stands.
        let done = keep_it(&["R02"], true).unwrap();
        assert_eq!(done[0].replaced.as_ref(), Some(&want));
        assert_eq!(done[0].kept.looks[0].picked, c);
        assert!(
            standing(&run, &read(&run, "R02").unwrap())
                .unwrap()
                .stands()
        );

        // A layer's words change: it falls again.
        crate::layers::save(&run, "global", "Ink on paper.", "person").unwrap();
        let s = standing(&run, &read(&run, "R02").unwrap()).unwrap();
        assert_eq!(
            s.fallen,
            [format!(
                "layer global changed since the decision was made: the decision names the words {}, now {}",
                &words[..12],
                &sha_of("Ink on paper.")[..12]
            )]
        );
        // The words put back: it stands, as nothing it names differs.
        crate::layers::save(&run, "global", "Chalk on slate.", "person").unwrap();
        assert!(
            standing(&run, &read(&run, "R02").unwrap())
                .unwrap()
                .stands()
        );

        // Approved with another picture: the decision is about a picture
        // that is no longer the pose's.
        let mut r = read(&run, "R02").unwrap();
        r.picked = a.clone();
        write(&run, &r).unwrap();
        let s = standing(&run, &r).unwrap();
        assert!(s.other_picture && !s.stands());
        assert_eq!(
            s.fallen,
            [
                "it was made about the approved picture bbbbbbbbbbbb, and the pose's approved picture is now aaaaaaaaaaaa"
            ]
        );

        // Taken back: all or nothing, and only the table goes.
        let none = unkeep(&run, &cells(&["R02", "R04"]), true).unwrap_err();
        assert_eq!(
            none,
            [(
                "R04".to_owned(),
                "its record keeps no decision to take back".to_owned()
            )]
        );
        assert!(read(&run, "R02").unwrap().kept.is_some());
        let back = unkeep(&run, &cells(&["R02"]), false).unwrap();
        assert_eq!(back.len(), 1);
        assert!(read(&run, "R02").unwrap().kept.is_some());
        unkeep(&run, &cells(&["R02"]), true).unwrap();
        let after = read(&run, "R02").unwrap();
        assert_eq!(after, Record { kept: None, ..r });
        assert_eq!(standing(&run, &after), None);
    }

    /// GitHub issue 106: the poses whose look is a pose are its followers,
    /// by a character's anchor and by a pose's own reference, less a pose
    /// whose look was taken off; a pose with followers shows them.
    #[test]
    fn a_poses_followers_are_the_poses_that_take_their_look_from_it() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "R01"}, {"cell": "R02"}, {"cell": "R03"}, {"cell": "R04"}, {"cell": "S01"}
            ]}]})
            .to_string(),
        )
        .unwrap();
        // The baker's poses R01 to R04; R01 is the look anchor.
        write_character(
            &run,
            &Character {
                name: "baker".into(),
                description: "He is a baker.".into(),
                look: Some("R01".into()),
                ..Character::default()
            },
        )
        .unwrap();
        for cell in ["R01", "R02", "R03", "R04"] {
            write(
                &run,
                &Record {
                    cell: cell.into(),
                    character: "baker".into(),
                    ..Record::default()
                },
            )
            .unwrap();
        }
        // R04's look was taken off in the editor; S01, of no character,
        // names R01 as its look itself.
        fs::write(refs_path(&run, "R04"), r#"{"look": false}"#).unwrap();
        fs::write(refs_path(&run, "S01"), r#"{"look": "R01"}"#).unwrap();
        assert_eq!(followers(&run, "R01"), ["R02", "R03", "S01"]);
        assert_eq!(look_of(&run, "R01"), None, "the anchor sends no look");
        assert_eq!(look_of(&run, "R02").as_deref(), Some("R01"));
        assert!(followers(&run, "R02").is_empty());
        assert_eq!(show(&run, "R01")["anchor_of"], json!(["R02", "R03", "S01"]));
        assert_eq!(show(&run, "R02")["anchor_of"], json!([]));
        // A pose that names another look of its own follows that one.
        fs::write(refs_path(&run, "R03"), r#"{"look": "R02"}"#).unwrap();
        assert_eq!(followers(&run, "R01"), ["R02", "S01"]);
        assert_eq!(followers(&run, "R02"), ["R03"]);
        // All of them in one pass says what asking a pose at a time says.
        let all = followers_all(&run);
        assert_eq!(
            all.keys().map(String::as_str).collect::<Vec<_>>(),
            ["R01", "R02"]
        );
        for cell in ["R01", "R02", "R03", "R04", "S01"] {
            assert_eq!(
                all.get(cell).cloned().unwrap_or_default(),
                followers(&run, cell),
                "{cell}"
            );
        }
    }

    /// During a pass a folder's link file is read once: a link taken away
    /// by hand in the middle of it still holds until the pass ends, one
    /// written by `link_source` is read again, and after the pass every
    /// ask reads the file.
    #[test]
    fn a_pass_reads_each_link_file_once() {
        let d = tempfile::tempdir().unwrap();
        let (home, source, other) = (
            d.path().join("home"),
            d.path().join("source"),
            d.path().join("other"),
        );
        link_source(&home, &source).unwrap();
        let record = poses(&home).join("R01.toml");
        assert_eq!(real(&record), source.join("poses/R01.toml"));
        links_read_once(|| {
            assert_eq!(real(&record), source.join("poses/R01.toml"));
            fs::remove_file(home.join(SOURCE_LINK)).unwrap();
            assert_eq!(real(&record), source.join("poses/R01.toml"));
            // A pass inside the pass ends nothing of it.
            links_read_once(|| assert_eq!(linked_source(&home), Some(source.clone())));
            assert_eq!(linked_source(&home), Some(source.clone()));
            link_source(&home, &other).unwrap();
            assert_eq!(real(&record), other.join("poses/R01.toml"));
        });
        fs::remove_file(home.join(SOURCE_LINK)).unwrap();
        assert_eq!(real(&record), record);
    }

    /// The pass over every pose reads what the poses share once: a
    /// character's record, though it has many poses (GitHub issue 230:
    /// each pose's look read the shared files again, and asking of each
    /// pose of a run of 1200 read them over a million times).
    #[test]
    fn a_pass_over_every_pose_reads_what_they_share_once() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        fs::create_dir_all(run.join("sheets")).unwrap();
        let cells: Vec<String> = (1..=30).map(|n| format!("R{n:02}")).collect();
        fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-01", "cells":
                cells.iter().map(|c| json!({"cell": c})).collect::<Vec<_>>()
            }]})
            .to_string(),
        )
        .unwrap();
        write_character(
            &run,
            &Character {
                name: "baker".into(),
                description: "He is a baker.".into(),
                look: Some("R01".into()),
                ..Character::default()
            },
        )
        .unwrap();
        for cell in &cells {
            write(
                &run,
                &Record {
                    cell: cell.clone(),
                    character: "baker".into(),
                    ..Record::default()
                },
            )
            .unwrap();
        }
        let alone: Vec<Option<String>> = cells.iter().map(|c| look_of(&run, c)).collect();
        assert_eq!(alone[0], None, "the anchor sends no look");
        assert!(alone[1..].iter().all(|l| l.as_deref() == Some("R01")));
        let mut shared = LookShared::default();
        for (cell, alone) in cells.iter().zip(&alone) {
            assert_eq!(&look_in(&run, cell, &mut shared), alone, "{cell}");
            // The character's record is taken away once read: a second
            // read of it would find none, and the pose would have no look.
            let _ = fs::remove_file(character_path(&run, "baker"));
        }
        assert_eq!(shared.characters.len(), 1);
        assert_eq!(look_of(&run, "R02"), None, "the record is gone");
    }

    #[test]
    fn a_poses_figure_box_is_kept_in_its_record_and_locked_with_it() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        fs::create_dir_all(run.join("poses").join("R01")).unwrap();
        fs::write(frame_path(run, "R01"), r#"{"size": [16, 48]}"#).unwrap();
        // A record written before the box was kept reads as having none,
        // and is written back without the key.
        write(
            run,
            &Record {
                cell: "R01".into(),
                prompt: "a baker".into(),
                ..Record::default()
            },
        )
        .unwrap();
        let text = fs::read_to_string(record_path(run, "R01")).unwrap();
        assert!(!text.contains("figure_box"), "{text}");
        assert_eq!(show(run, "R01")["figure_box"], Value::Null);
        // The original is 64 by 192: the middle tile is the figure.
        let r = set_figure_box(run, "R01", Some([0, 64, 64, 64])).unwrap();
        assert_eq!(r.prompt, "a baker", "the rest of the record stays");
        assert_eq!(read(run, "R01").unwrap().figure_box, Some([0, 64, 64, 64]));
        assert_eq!(show(run, "R01")["figure_box"], json!([0, 64, 64, 64]));
        // A box outside the original, or with no height, is refused.
        assert!(set_figure_box(run, "R01", Some([0, 160, 64, 64])).is_err());
        assert!(set_figure_box(run, "R01", Some([0, 0, 64, 0])).is_err());
        // An approved pose is locked.
        let mut r = read(run, "R01").unwrap();
        r.approved = true;
        write(run, &r).unwrap();
        let e = set_figure_box(run, "R01", None).unwrap_err();
        assert!(e.contains("approved"), "{e}");
        r.approved = false;
        write(run, &r).unwrap();
        set_figure_box(run, "R01", None).unwrap();
        assert_eq!(read(run, "R01").unwrap().figure_box, None);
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

    /// A made-up character's approved prompt: four sentences, the third
    /// its pose sentence.
    const APPROVED: &str = "@orig is 8-bit art; redraw it as a chalk drawing. Keep the green background, do not change it to white. Pose and expression, as in @orig: the baker stands, arms down. Match @look's shading exactly: soft chalk, no outline.";

    /// A run with R01 approved on [`APPROVED`] and R02, R03 other poses of
    /// the same character (one label), S01 another figure.
    fn baker(d: &Path) -> (PathBuf, Vec<String>) {
        let run = run_dir(d, "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[
                {"cell":"R01","slot":"entity.baker","label":"baker","pose":"stands, arms down"},
                {"cell":"R02","slot":"entity.baker","label":"baker","pose":"kneads the dough"},
                {"cell":"R03","slot":"entity.baker","label":"baker","pose":""},
                {"cell":"S01","slot":"entity.cat","label":"cat","pose":"sleeps"}]}]}"#,
        )
        .unwrap();
        let pic = d.join("a.png");
        fs::write(&pic, b"first").unwrap();
        add_candidate(&run, "R01", &pic, &made(APPROVED)).unwrap();
        approve(&run, "R01", None).unwrap();
        let same = same_character(&run.join("sheets"), "R02");
        assert_eq!(same, ["R01", "R03"]);
        (run, same)
    }

    /// GitHub issue 91: a worker's new pose of a character with an approved
    /// pose takes the approved prompt with only the pose sentence changed,
    /// and its record names the approved pose; a prompt that adds or drops
    /// a sentence outside the pose sentence is refused, naming it; the
    /// person's own prompt is never held to it.
    #[test]
    fn a_workers_new_pose_copies_the_characters_approved_prompt() {
        let d = tempfile::tempdir().unwrap();
        let (run, same) = baker(d.path());
        let ask = |cell: &str, made: &str, whole: bool, add: Option<&str>| {
            worker_prompt(&run, cell, &same, made, whole, add, true)
        };
        // The call's own words give only the pose sentence.
        let made = "Some other template. Pose and expression, as in @orig: the baker kneads the dough. A line of the template's.";
        let want = APPROVED.replace("the baker stands, arms down", "the baker kneads the dough");
        assert_eq!(ask("R02", made, false, None).unwrap(), Some(want.clone()));
        let r = read(&run, "R02").unwrap();
        assert_eq!(
            (r.prompt.as_str(), r.copied_from.as_str()),
            (want.as_str(), "R01")
        );
        assert_eq!(r.copied_sha256, sha_of(APPROVED));
        assert_eq!(next_prompt(&run, "R02").unwrap(), want);
        assert_eq!(show(&run, "R02")["copied_behind"], false);
        // Run again, the record's prompt passes as it is.
        assert_eq!(ask("R02", made, false, None).unwrap(), Some(want.clone()));

        // A sentence added outside the pose sentence: refused, named,
        // nothing kept.
        let e = ask("R03", made, false, Some("His left hand is an open clamp.")).unwrap_err();
        assert!(
            e.contains("added: \"His left hand is an open clamp.\""),
            "{e}"
        );
        assert!(e.contains("R01"), "{e}");
        assert!(read(&run, "R03").is_none());
        // A record's prompt (a worker wrote the file) that drops one.
        let dropped = want.replace(" Keep the green background, do not change it to white.", "");
        let mut rec = read(&run, "R02").unwrap();
        rec.prompt.clone_from(&dropped);
        write(&run, &rec).unwrap();
        let e = ask("R02", made, false, None).unwrap_err();
        assert!(
            e.contains("dropped: \"Keep the green background, do not change it to white.\""),
            "{e}"
        );
        assert!(!e.contains("added:"), "{e}");
        // A whole prompt of the worker's own is held the same way.
        let e = ask(
            "R03",
            "Draw a baker. Pose and expression: waving.",
            true,
            None,
        )
        .unwrap_err();
        assert!(
            e.contains("added: \"Draw a baker.\"") && e.contains("dropped:"),
            "{e}"
        );
        // With no pose sentence marked in either, one changed sentence
        // is the pose's; a second changed one is refused.
        let plain = "Draw him in chalk. He stands still. Keep the green ground.";
        assert!(
            outside_slot(
                plain,
                "Draw him in chalk. He kneads dough. Keep the green ground."
            )
            .is_empty()
        );
        assert_eq!(
            outside_slot(
                plain,
                "Draw him in ink. He kneads dough. Keep the green ground."
            )
            .added
            .len(),
            2
        );
        // A second pose sentence is a sentence added.
        let two = format!("{want} Pose and expression: and a long tale of each hand.");
        assert_eq!(
            outside_slot(APPROVED, &two).added,
            ["Pose and expression: and a long tale of each hand."]
        );

        // The person set the same words in the pose editor: theirs, kept.
        by_person(&run, "R02", &same).unwrap();
        assert_eq!(ask("R02", made, false, None).unwrap(), None);
        let r = read(&run, "R02").unwrap();
        assert_eq!((r.prompt, r.copied_from.as_str()), (dropped, ""));
        // Another figure, with no approved pose of its own, is as it was.
        let cat = same_character(&run.join("sheets"), "S01");
        assert!(cat.is_empty());
        assert_eq!(
            worker_prompt(&run, "S01", &cat, "Draw a cat.", true, None, true).unwrap(),
            None
        );
        // The approved prompt changes: the pose that copied it is behind.
        let mut a = read(&run, "R01").unwrap();
        a.prompt.push_str(" No glow.");
        write(&run, &a).unwrap();
        fs::remove_file(record_path(&run, "R03")).ok();
        ask("R03", made, false, None).unwrap();
        assert_eq!(show(&run, "R03")["copied_behind"], false);
        a.prompt.push_str(" No rim.");
        write(&run, &a).unwrap();
        assert_eq!(show(&run, "R03")["copied_behind"], true);
    }

    /// A pose with no words yet shows its character's approved prompt with
    /// its own pose sentence; one with no pose words gets none.
    #[test]
    fn a_new_pose_starts_from_the_approved_prompt_in_the_editor() {
        let d = tempfile::tempdir().unwrap();
        let (run, _) = baker(d.path());
        let v = show(&run, "R02");
        assert_eq!(v["starts_from"], "R01");
        assert_eq!(
            v["prompt"],
            APPROVED.replace(
                "Pose and expression, as in @orig: the baker stands, arms down.",
                "Pose and expression, as in @orig: kneads the dough."
            )
        );
        assert_eq!(
            show(&run, "R03")["prompt"],
            APPROVED.replace(
                " Pose and expression, as in @orig: the baker stands, arms down.",
                ""
            )
        );
        assert!(show(&run, "S01").get("starts_from").is_none());
    }

    /// A reference taken off takes its sentence with it: the sentence is
    /// the text from the end of the one before to its own end, and a
    /// longer tag that starts the same is another reference.
    #[test]
    fn a_removed_references_sentence_goes_and_a_left_one_is_flagged() {
        let (rest, gone) = without_tag(APPROVED, "look");
        assert_eq!(
            gone,
            ["Match @look's shading exactly: soft chalk, no outline."]
        );
        assert_eq!(
            rest,
            "@orig is 8-bit art; redraw it as a chalk drawing. Keep the green background, do not change it to white. Pose and expression, as in @orig: the baker stands, arms down."
        );
        let lines = "First line of @orig.\nGive him the face in @face: the same eyes.\nLast, @pose_R01's hat (not @pose_R011).";
        assert_eq!(
            without_tag(lines, "face").0,
            "First line of @orig.\nLast, @pose_R01's hat (not @pose_R011)."
        );
        assert_eq!(without_tag(lines, "pose_R0").1, Vec::<String>::new());
        assert_eq!(tags_named(lines), ["orig", "face", "pose_R01", "pose_R011"]);
        assert_eq!(
            tags_named("write to me@place.example, 50% @ 2x"),
            Vec::<String>::new()
        );
        let sent = vec!["orig".to_owned(), "pose_R01".to_owned()];
        assert_eq!(dangling(lines, &sent), ["face", "pose_R011"]);

        // On a pose's record: the sentence goes from its kept prompt.
        let d = tempfile::tempdir().unwrap();
        let (run, same) = baker(d.path());
        assert!(remove_tag_sentences(&run, "R02", &["look".into()]).is_err());
        set_prompt(&run, "R02", APPROVED).unwrap();
        by_person(&run, "R02", &same).unwrap();
        let gone = remove_tag_sentences(&run, "R02", &["look".into(), "face".into()]).unwrap();
        assert_eq!(gone.len(), 1);
        let r = read(&run, "R02").unwrap();
        assert!(!r.prompt.contains("@look") && r.prompt.contains("Keep the green"));
        // Still the person's own words.
        assert_eq!(r.person_sha256, sha_of(&r.prompt));
        // An approved pose keeps its words.
        assert!(remove_tag_sentences(&run, "R01", &["look".into()]).is_err());
    }

    /// GitHub issue 95, landing 1: an approved pose keeps the prompt and
    /// references of the call that made its picture, whatever its record's
    /// prompt becomes after; a record approved before that was kept shows
    /// its picked candidate's line, and nothing is written to show it.
    #[test]
    fn an_approved_pose_keeps_the_prompt_that_made_its_picture() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "rooftop", "chalk");
        let (a, b) = (d.path().join("a.png"), d.path().join("b.png"));
        fs::write(&a, b"first").unwrap();
        fs::write(&b, b"second").unwrap();
        let made_with = "Redraw @orig in chalk. Keep the green ground. He waves.";
        let one = add_candidate(&run, "R01", &a, &made(made_with)).unwrap();
        add_candidate(&run, "R01", &b, &made("Redraw @orig in ink.")).unwrap();
        // The record's prompt is other words than the picked picture's.
        set_prompt(&run, "R01", "Redraw @orig in ink.").unwrap();
        let r = approve(&run, "R01", Some(&one.sha256)).unwrap();
        assert_eq!(r.approved_prompt, made_with);
        assert_eq!(r.approved_refs, ["orig", "outline"]);
        assert_eq!(r.prompt, "Redraw @orig in ink.");
        // The prompt edited after approval, as a hand edit of the file did.
        let mut r = read(&run, "R01").unwrap();
        r.prompt = "Redraw @orig  in chalk.\nHe waves. No glow.".into();
        write(&run, &r).unwrap();
        let v = show(&run, "R01");
        assert_eq!(v["approved_prompt"], made_with);
        assert_eq!(v["approved_refs"], json!(["orig", "outline"]));
        assert_eq!(v["approved_differs"], true);
        assert_eq!(
            v["approved_diff"]["dropped"],
            json!(["Keep the green ground."])
        );
        assert_eq!(v["approved_diff"]["added"], json!(["No glow."]));
        // The same words on other lines are the same words.
        r.prompt = "Redraw @orig in chalk.\nKeep the green   ground. He waves.".into();
        write(&run, &r).unwrap();
        let v = show(&run, "R01");
        assert_eq!(v["approved_differs"], false);
        assert_eq!(v["approved_diff"], json!({"added": [], "dropped": []}));
        // A record approved before the words were kept: the picked
        // candidate's line is shown, and the record is not written.
        r.approved_prompt.clear();
        r.approved_refs.clear();
        r.prompt = "Redraw @orig in ink.".into();
        write(&run, &r).unwrap();
        let before = fs::read_to_string(record_path(&run, "R01")).unwrap();
        let v = show(&run, "R01");
        assert_eq!(v["approved_prompt"], made_with);
        assert_eq!(v["approved_refs"], json!(["orig", "outline"]));
        assert_eq!(v["approved_differs"], true);
        assert_eq!(
            fs::read_to_string(record_path(&run, "R01")).unwrap(),
            before
        );
        // Approving again with another candidate takes that one's words.
        r.approved = false;
        write(&run, &r).unwrap();
        let r = approve(&run, "R01", None).unwrap();
        assert_eq!(r.approved_prompt, "Redraw @orig in ink.");
        // A pose not approved shows none.
        let mut open = r;
        open.approved = false;
        write(&run, &open).unwrap();
        assert!(show(&run, "R01").get("approved_prompt").is_none());
    }

    /// GitHub issue 95, landing 2: each sentence of a pose's kept prompt
    /// is marked by how many poses of the run share it, read from the
    /// whole prompts as they are.
    #[test]
    fn a_prompts_sentences_are_marked_by_how_many_poses_share_them() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[
                {"cell":"R01","slot":"entity.baker","label":"baker","pose":"stands"},
                {"cell":"R02","slot":"entity.baker","label":"baker","pose":"kneads"},
                {"cell":"R03","slot":"entity.baker","label":"baker","pose":"waves"},
                {"cell":"R04","slot":"entity.baker","label":"baker","pose":"sleeps"},
                {"cell":"S01","slot":"entity.cat","label":"cat","pose":"sleeps"},
                {"cell":"S02","slot":"entity.cat","label":"cat","pose":"jumps"},
                {"cell":"T01","slot":"entity.owl","label":"owl","pose":"sits"}]}]}"#,
        )
        .unwrap();
        let all = "Redraw @orig in chalk.";
        let baker = "He is a baker: a tall white hat.";
        let ground = "Keep the green ground.";
        set_prompt(&run, "R01", &format!("{all} {baker} {ground} He stands.")).unwrap();
        // The same sentences on lines of their own and with wider space.
        set_prompt(
            &run,
            "R02",
            &format!("Redraw  @orig in chalk.\n{baker}\n{ground}\nHe kneads."),
        )
        .unwrap();
        set_prompt(&run, "R03", &format!("{all} {baker} He waves.")).unwrap();
        // R04 has no prompt and is not counted. S02 has only its last
        // call's words.
        set_prompt(&run, "S01", &format!("{all} It is a cat. {ground}")).unwrap();
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        add_candidate(&run, "S02", &pic, &made(&format!("{all} It is a cat."))).unwrap();
        set_prompt(&run, "T01", &format!("{all} It is an owl.")).unwrap();

        let marks = |cell: &str| -> Vec<(String, String)> {
            sentence_marks(&run, cell)
                .into_iter()
                .map(|m| (m.text, m.mark))
                .collect()
        };
        let pair = |t: &str, m: &str| (t.to_owned(), m.to_owned());
        assert_eq!(
            marks("R01"),
            [
                pair(all, "in all 6 poses"),
                pair(baker, "in all of this character's (3 poses)"),
                pair(ground, "in 3 of 6 poses"),
                pair("He stands.", "this pose only"),
            ]
        );
        let m = &sentence_marks(&run, "R02")[2];
        assert_eq!(
            (m.poses, m.of, m.character, m.of_character),
            (3, 6, 2, 3),
            "{m:?}"
        );
        assert_eq!(m.text, ground);
        assert_eq!(
            marks("S02"),
            [
                pair(all, "in all 6 poses"),
                pair("It is a cat.", "in all of this character's (2 poses)"),
            ]
        );
        // A character of one pose gets no character mark.
        assert_eq!(marks("T01")[1], pair("It is an owl.", "this pose only"));
        assert!(marks("R04").is_empty());
        // The pose's reply carries them.
        assert_eq!(show(&run, "R01")["marks"][1]["mark"], marks("R01")[1].1);
    }

    /// GitHub issue 113: a prune takes the pictures of an approved pose's
    /// candidates made before its approved one and keeps their lines,
    /// marked; a picture in use as a reference, the approved candidate,
    /// every later one and an open pose's all stay, and so does the ledger.
    #[test]
    fn a_prune_takes_the_candidates_older_than_the_approved_one_unless_in_use() {
        let d = tempfile::tempdir().unwrap();
        let run = run_dir(d.path(), "rooftop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[{"cell":"R01"},{"cell":"R02"},{"cell":"R03"},{"cell":"R04"},{"cell":"R05"}]}]}"#,
        )
        .unwrap();
        // A candidate made at `at`, its picture's bytes its own name.
        let put = |cell: &str, round: u32, at: u64, refs: &[&str]| -> String {
            let bytes = format!("{cell} picture {round}");
            let sha = sha_of(&bytes);
            let pic = picture(&run, cell, &sha);
            fs::create_dir_all(pic.parent().unwrap()).unwrap();
            fs::write(&pic, &bytes).unwrap();
            let line = json!({"sha256": sha, "round": round, "model": "seedream5.5", "credits": 2,
                "prompt": format!("Words of round {round}."), "refs": refs, "made_ms": at});
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(candidates_path(&run, cell))
                .unwrap();
            writeln!(f, "{line}").unwrap();
            sha
        };
        let has = |cell: &str, sha: &str| picture(&run, cell, sha).is_file();
        // R01: three older candidates, the fourth approved, a fifth after.
        let r1: Vec<String> = (1..=5u32)
            .map(|n| put("R01", n, u64::from(n) * 10, &["orig"]))
            .collect();
        approve(&run, "R01", Some(&r1[3])).unwrap();
        // R02 takes its look from R01, and its approved picture was made
        // when R01's picture was the second: a call sent it, so the run
        // kept its bytes as a reference.
        let r2 = put("R02", 1, 25, &["orig", "look"]);
        fs::write(refs_path(&run, "R02"), r#"{"look":"R01"}"#).unwrap();
        approve(&run, "R02", Some(&r2)).unwrap();
        fs::create_dir_all(run.join("kept")).unwrap();
        fs::write(
            run.join("kept").join(format!("{}.png", r1[1])),
            "R01 picture 2",
        )
        .unwrap();
        // R03: its older candidate was copied into refs/ as a face.
        let r3: Vec<String> = (1..=2u32)
            .map(|n| put("R03", n, u64::from(n) * 10, &["orig"]))
            .collect();
        approve(&run, "R03", Some(&r3[1])).unwrap();
        fs::create_dir_all(run.join("refs")).unwrap();
        fs::write(run.join("refs/face.png"), "R03 picture 1").unwrap();
        // R04 is open: nothing of it goes.
        let r4: Vec<String> = (1..=3u32)
            .map(|n| put("R04", n, u64::from(n) * 10, &["orig"]))
            .collect();
        // R05: three older candidates and nothing using them.
        let r5: Vec<String> = (1..=4u32)
            .map(|n| put("R05", n, u64::from(n) * 10, &["orig"]))
            .collect();
        approve(&run, "R05", Some(&r5[3])).unwrap();
        fs::write(run.join("ledger.jsonl"), "{\"event\":\"downloaded\"}\n").unwrap();
        let lines = |cell: &str| fs::read_to_string(candidates_path(&run, cell)).unwrap();
        let was = (lines("R01"), lines("R04"));

        // Without the word to write: the list and the bytes, nothing gone.
        let listed = prune(&run, 0, false).unwrap();
        let went = |p: &Prune| -> Vec<(String, String)> {
            p.goes
                .iter()
                .map(|g| (g.cell.clone(), g.sha256.clone()))
                .collect()
        };
        let all = vec![
            ("R01".to_owned(), r1[0].clone()),
            ("R01".to_owned(), r1[2].clone()),
            ("R05".to_owned(), r5[0].clone()),
            ("R05".to_owned(), r5[1].clone()),
            ("R05".to_owned(), r5[2].clone()),
        ];
        assert_eq!(went(&listed), all);
        assert_eq!(listed.bytes, 5 * "R01 picture 1".len() as u64);
        assert_eq!(listed.approved, 4);
        assert!(!listed.written);
        assert_eq!((lines("R01"), lines("R04")), was);
        assert!(r1.iter().all(|s| has("R01", s)));
        let why: Vec<(&str, &str)> = listed
            .in_use
            .iter()
            .map(|u| (u.cell.as_str(), u.why.as_str()))
            .collect();
        assert_eq!(
            why,
            [
                ("R01", "the look R02's approved picture was made with"),
                ("R03", "refs/face.png is a copy of it"),
            ]
        );
        assert_eq!(listed.in_use[0].sha256, r1[1]);
        // The newest of the older ones kept on request.
        assert_eq!(
            went(&prune(&run, 2, false).unwrap()),
            [
                ("R01".to_owned(), r1[0].clone()),
                ("R05".to_owned(), r5[0].clone())
            ]
        );

        // Written: the pictures go, the lines stay with their mark.
        let done = prune(&run, 0, true).unwrap();
        assert_eq!(went(&done), all);
        assert!(done.written);
        assert!(!has("R01", &r1[0]) && !has("R01", &r1[2]));
        assert!(has("R01", &r1[1]), "another pose's look stays");
        assert!(has("R01", &r1[3]), "the approved candidate stays");
        assert!(has("R01", &r1[4]), "a candidate made after it stays");
        assert!(has("R03", &r3[0]), "a picture refs/ holds a copy of stays");
        assert!(r4.iter().all(|s| has("R04", s)), "an open pose keeps all");
        assert!(r5[..3].iter().all(|s| !has("R05", s)) && has("R05", &r5[3]));
        let c = candidates(&run, "R01");
        assert_eq!(
            c.iter().map(|x| x.pruned).collect::<Vec<_>>(),
            [true, false, true, false, false]
        );
        assert_eq!(c[0].prompt, "Words of round 1.");
        assert_eq!(c[0].round, 1);
        assert_eq!(lines("R04"), was.1);
        assert_eq!(
            fs::read_to_string(run.join("ledger.jsonl")).unwrap(),
            "{\"event\":\"downloaded\"}\n"
        );
        assert!(run.join("kept").join(format!("{}.png", r1[1])).is_file());
        // The record is as it was, and its reply marks the pruned ones.
        let rec = read(&run, "R01").unwrap();
        assert!(rec.approved && rec.picked == r1[3]);
        let v = show(&run, "R01");
        assert_eq!(v["candidates"][0]["pruned"], true);
        assert!(v["candidates"][1].get("pruned").is_none());
        assert_eq!(v["candidates"].as_array().unwrap().len(), 5);
        // Nothing more to take the second time.
        let again = prune(&run, 0, true).unwrap();
        assert!(again.goes.is_empty() && again.bytes == 0);
        // A pruned candidate can't be approved, and the next round's number
        // still follows the last.
        let mut open = rec;
        open.approved = false;
        write(&run, &open).unwrap();
        let e = approve(&run, "R01", Some(&r1[0])).unwrap_err();
        assert!(e.contains("pruned"), "{e}");
        let next = d.path().join("next.png");
        fs::write(&next, b"a sixth").unwrap();
        assert_eq!(
            add_candidate(&run, "R01", &next, &made("More words."))
                .unwrap()
                .round,
            6
        );
    }

    /// A made-up run for the recipe's tests: two poses of a baker, R01 the
    /// one R02 takes its look from, with the theme's prompts in layers and
    /// R02 composing from them. What R02's calls send, by tag.
    fn recipe_run(d: &Path) -> (PathBuf, Vec<String>) {
        use crate::layers;
        let run = run_dir(d, "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[{"cell":"R01"},{"cell":"R02"},{"cell":"R03"}]}]}"#,
        )
        .unwrap();
        let mut l = layers::Layers::default();
        l.theme.global = "Redraw @orig in chalk.".into();
        l.theme.refs.insert(
            "look".into(),
            "Match @look's shading (his {look_features}).".into(),
        );
        l.theme
            .refs
            .insert("outline".into(), "@outline is his shape: fill it.".into());
        l.characters.insert(
            "baker".into(),
            layers::Words {
                name: "baker".into(),
                description: "He is a baker: a white hat.".into(),
                look_features: "hat and apron".into(),
                bank: None,
                ground: String::new(),
                look: String::new(),
                look_form: String::new(),
            },
        );
        layers::write(&run, &l).unwrap();
        layers::save(
            &run,
            "global",
            "Redraw @orig in chalk. Keep the green ground.",
            "person",
        )
        .unwrap();
        layers::set_own(
            &run,
            "R02",
            &layers::Own {
                pose: Some("Pose and expression, as in @orig: he kneads.".into()),
                character: Some("baker".into()),
                ..layers::Own::default()
            },
        )
        .unwrap();
        fs::write(refs_path(&run, "R02"), r#"{"look":"R01"}"#).unwrap();
        (run, vec!["orig".into(), "outline".into(), "look".into()])
    }

    /// A picture file with these bytes, and their sha256.
    fn pic(d: &Path, bytes: &str) -> (PathBuf, String) {
        let f = d.join(format!("{}.png", &sha_of(bytes)[..8]));
        fs::write(&f, bytes).unwrap();
        (f, sha_of(bytes))
    }

    /// What a call for R02 sent, as `gp theme generate --enhance` keeps it:
    /// its look R01's candidate `look`.
    fn sent_for(run: &Path, d: &Path, look: &str, tags: &[String], words: &str) -> Sent {
        let (orig, orig_sha) = pic(d, "the original's frame");
        let (outline, outline_sha) = pic(d, "its outline");
        let look_file = picture(run, "R01", look);
        let (versions, own) =
            crate::layers::made_from(run, "R02", tags, None, words).expect("it composes");
        Sent {
            settings: [("ratio", "auto_1k"), ("size", "512x1024")]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            references: vec![
                sent_ref(run, "R02", "orig", &orig, &orig_sha, Some([0, 64, 64, 64])),
                sent_ref(
                    run,
                    "R02",
                    "outline",
                    &outline,
                    &outline_sha,
                    Some([0, 64, 64, 64]),
                ),
                sent_ref(run, "R02", "look", &look_file, look, Some([0, 64, 64, 64])),
            ],
            layers: versions,
            own: Some(own),
            call: "enhance:R02@0123456789abcdef".into(),
            task: "task-7".into(),
            figure_box: Some([0, 64, 64, 64]),
            ..Sent::default()
        }
    }

    /// GitHub issue 114, its own test: approve a candidate, then change the
    /// pose's model, its look and a layer, and the record still says what
    /// made the approved picture: the model and its settings, each reference
    /// by content, the layers' versions and the pose's own parts, the figure
    /// box, the paste, the outline score, the call and gp's version.
    #[test]
    fn an_approved_pose_keeps_the_whole_recipe_of_its_picture() {
        use crate::layers;
        let d = tempfile::tempdir().unwrap();
        let (run, tags) = recipe_run(d.path());
        // R01's picture, the look; R02's candidate made with it.
        let (f, _) = pic(d.path(), "R01, drawn");
        let look = add_candidate(&run, "R01", &f, &made("Draw him."))
            .unwrap()
            .sha256;
        let words = layers::prompt(&run, "R02", &tags).unwrap().text;
        let sent = sent_for(&run, d.path(), &look, &tags, &words);
        set_figure_box(&run, "R02", Some([0, 64, 64, 64])).unwrap();
        let (f, _) = pic(d.path(), "R02, drawn");
        let m = Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.93),
            prompt: &words,
            refs: tags.clone(),
        };
        let c = add_candidate_sent(&run, "R02", &f, &m, Some(&sent)).unwrap();
        // The candidate's line has what was sent, and reads back.
        assert_eq!(c.gp, GP_VERSION);
        let back = candidates(&run, "R02");
        assert_eq!(back, vec![c.clone()]);
        assert_eq!(back[0].references[2].from, "look");
        assert_eq!(back[0].references[2].pose, "R01");
        assert_eq!(back[0].references[2].candidate, look);
        assert_eq!(back[0].references[1].from, "outline");
        assert_eq!(back[0].references[1].figure_box, Some([0, 64, 64, 64]));
        assert!(back[0].references[0].of_the_original());
        assert!(!back[0].references[2].of_the_original());
        let placed = Placed {
            rect: [8, 8, 16, 32],
            fit_to: Some([8, 24, 16, 16]),
            figure: true,
            placement: String::new(),
        };
        let r = approve_placed(&run, "R02", Some(&c.sha256), Some(placed)).unwrap();
        let recipe = r.approved_recipe.clone().expect("a recipe");
        assert_eq!(recipe.unknown(), Vec::<&str>::new());
        let record = fs::read_to_string(record_path(&run, "R02")).unwrap();
        assert!(record.contains("[approved_recipe]"), "{record}");
        assert!(
            record.contains("[[approved_recipe.references]]"),
            "{record}"
        );
        // The older fields stay for readers that know only those.
        assert_eq!(r.approved_prompt, words);
        assert_eq!(r.approved_refs, tags);

        // Afterwards: another model on the record, another look, another
        // candidate of the look's pose, and the global words saved again.
        let global_then = layers::history(&run, Some("global"))
            .last()
            .unwrap()
            .sha256
            .clone();
        let mut open = read(&run, "R02").unwrap();
        open.model = "gen4_image".into();
        write(&run, &open).unwrap();
        fs::write(refs_path(&run, "R02"), r#"{"look":"R03"}"#).unwrap();
        let (f, _) = pic(d.path(), "R01, drawn again");
        add_candidate(&run, "R01", &f, &made("Draw him again.")).unwrap();
        layers::save(&run, "global", "Redraw @orig in ink.", "person").unwrap();

        let now = read(&run, "R02").unwrap();
        assert_eq!(now.model, "gen4_image");
        let a = now.approved_recipe.expect("still there");
        assert_eq!(a, recipe);
        assert_eq!(a.candidate, c.sha256);
        assert_eq!(a.model, "seedream5.5");
        assert_eq!(a.prompt, words);
        assert_eq!(a.settings.get().unwrap()["ratio"], "auto_1k");
        assert_eq!(a.settings.get().unwrap()["size"], "512x1024");
        let refs = a.references.get().unwrap();
        assert_eq!(refs.len(), 3);
        assert_eq!(
            (
                refs[2].tag.as_str(),
                refs[2].pose.as_str(),
                &refs[2].candidate,
                &refs[2].sha256
            ),
            ("look", "R01", &look, &look)
        );
        let vs = a.layers.get().unwrap();
        let global = vs.iter().find(|v| v.layer == "global").unwrap();
        assert_eq!(global.sha256, global_then);
        assert_ne!(
            global.sha256,
            layers::history(&run, Some("global")).last().unwrap().sha256
        );
        // The version's words are still in the history, by that sha.
        assert!(
            layers::history(&run, Some("global"))
                .iter()
                .any(|v| v.sha256 == global.sha256 && v.text.contains("green ground"))
        );
        assert!(vs.iter().any(|v| v.layer == "ref:look"));
        assert!(
            vs.iter()
                .any(|v| v.layer == "character:baker:look_features")
        );
        assert_eq!(
            a.own.get().unwrap().pose,
            "Pose and expression, as in @orig: he kneads."
        );
        assert_eq!(a.figure_box, Kept::Is([0, 64, 64, 64]));
        let p = a.paste.get().unwrap();
        assert_eq!(
            (p.rect, p.fit_to, p.figure),
            ([8, 8, 16, 32], Some([8, 24, 16, 16]), true)
        );
        assert_eq!(p.placement, "height");
        assert_eq!(a.outline, Kept::Is(0.93));
        assert_eq!(a.call, "enhance:R02@0123456789abcdef");
        assert_eq!(a.task, "task-7");
        assert_eq!(a.gp, GP_VERSION);
        assert!(a.approved_ms > 0 && a.made_ms == Kept::Is(c.made_ms));
        // The pose's reply carries it, with the line the page shows.
        let v = show(&run, "R02");
        assert_eq!(
            v["approved_recipe_line"],
            "made with seedream5.5, 3 references"
        );
        let text = v["approved_recipe_text"].as_str().unwrap();
        assert!(
            text.contains("model: seedream5.5") && text.contains("ratio auto_1k"),
            "{text}"
        );
        assert!(
            text.contains(&format!("@look: pose R01 @ {}", &look[..12])),
            "{text}"
        );
        assert!(text.contains("figure box 0,64 64 by 64"), "{text}");
        assert_eq!(v["approved_recipe"]["model"], "seedream5.5");

        // A candidate made before its line kept these: every such field
        // says unknown in the record, and none is dropped.
        let old = json!({"sha256": sha_of("R03, drawn"), "round": 1, "model": "gen4_image",
            "credits": 2, "prompt": "Draw him.", "refs": ["orig"], "made_ms": 5});
        fs::write(candidates_path(&run, "R03"), format!("{old}\n")).unwrap();
        fs::create_dir_all(picture(&run, "R03", "x").parent().unwrap()).unwrap();
        fs::write(picture(&run, "R03", &sha_of("R03, drawn")), "R03, drawn").unwrap();
        assert_eq!(candidates(&run, "R03").len(), 1, "an old line still reads");
        let r = approve(&run, "R03", None).unwrap();
        let a = r.approved_recipe.unwrap();
        assert_eq!(a.model, "gen4_image");
        assert_eq!(a.prompt, "Draw him.");
        assert_eq!(
            a.unknown(),
            vec![
                "settings",
                "references",
                "layers",
                "own",
                "paste",
                "call",
                "task",
                "gp"
            ]
        );
        assert_eq!(a.figure_box, Kept::none());
        assert_eq!(a.outline, Kept::Not("not measured".into()));
        let record = fs::read_to_string(record_path(&run, "R03")).unwrap();
        for k in [
            "settings",
            "references",
            "layers",
            "own",
            "paste",
            "call",
            "task",
            "gp",
        ] {
            assert!(
                record.contains(&format!("{k} = \"unknown\"")),
                "{k}: {record}"
            );
        }
        assert!(record.contains("figure_box = \"none\""), "{record}");
        assert_eq!(read(&run, "R03").unwrap().approved_recipe.unwrap(), a);
        assert_eq!(
            show(&run, "R03")["approved_recipe_line"],
            "made with gen4_image, references unknown"
        );
        // An unlocked pose shows no recipe; its record keeps it.
        let mut r = read(&run, "R03").unwrap();
        r.approved = false;
        write(&run, &r).unwrap();
        assert!(show(&run, "R03").get("approved_recipe").is_none());
    }

    /// GitHub issue 114: `recipe_check` reads each approved pose's recipe
    /// (complete, fields unknown, a named picture gone), and `recipe_fill`
    /// fills a pose approved before the recipe was kept from its candidate's
    /// line, the ledger, the enhance run's record and the layers' history,
    /// leaving what nothing records unknown; without the word to write it
    /// only lists.
    #[test]
    fn a_recipe_is_checked_and_filled_from_what_the_run_still_records() {
        use crate::layers;
        let d = tempfile::tempdir().unwrap();
        let (run, tags) = recipe_run(d.path());
        let (f, _) = pic(d.path(), "R01, drawn");
        let look = add_candidate(&run, "R01", &f, &made("Draw him."))
            .unwrap()
            .sha256;
        // R02, approved as a gp before the recipe left it: a line with no
        // more than the words and tags, and a record with no recipe.
        let words = layers::prompt(&run, "R02", &tags).unwrap().text;
        let (f, sha) = pic(d.path(), "R02, drawn");
        let m = Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.9),
            prompt: &words,
            refs: tags.clone(),
        };
        add_candidate(&run, "R02", &f, &m).unwrap();
        approve(&run, "R02", None).unwrap();
        let mut r = read(&run, "R02").unwrap();
        r.approved_recipe = None;
        write(&run, &r).unwrap();
        let before = fs::read(record_path(&run, "R02")).unwrap();

        let checked = recipe_check(&run);
        assert_eq!(checked.len(), 1, "R01 isn't approved");
        assert!(!checked[0].recipe && !checked[0].complete());

        // What the run still records: the ledger's lines for the call, and
        // the enhance run's record beside the result, which is still the
        // approved picture.
        fs::write(
            run.join("ledger.jsonl"),
            format!(
                "{}\n{}\n{}\n",
                json!({"event": "submitted", "call": "enhance:R02", "key": "enhance:R02@aa11", "attempt": 0, "task": "task-9"}),
                json!({"event": "downloaded", "call": "enhance:R02", "key": "enhance:R02@aa11", "attempt": 0, "note": sha}),
                json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@bb22", "attempt": 0, "note": look}),
            ),
        )
        .unwrap();
        let out = run.join("sheets/results");
        fs::create_dir_all(&out).unwrap();
        fs::write(out.join("R02.enhanced.png"), "R02, drawn").unwrap();
        let (orig, orig_sha) = pic(d.path(), "the original's frame");
        fs::write(
            out.join("R02.enhanced.json"),
            json!({"format": "gp-enhance 1", "cell": "R02", "model": "seedream5.5", "ratio": "auto_1k",
                "quality": null, "references": [
                    {"tag": "orig", "file": orig, "sha256": orig_sha},
                    {"tag": "look", "file": picture(&run, "R01", &look), "sha256": look}]})
            .to_string(),
        )
        .unwrap();

        // A list only: nothing written.
        let listed = recipe_fill(&run, false).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].filled, vec!["recipe"]);
        // No frame was kept for this made-up pose, so its paste is unknown too.
        assert_eq!(listed[0].unknown, vec!["paste", "gp"]);
        assert_eq!(fs::read(record_path(&run, "R02")).unwrap(), before);

        let filled = recipe_fill(&run, true).unwrap();
        assert_eq!(filled, listed);
        let a = read(&run, "R02").unwrap().approved_recipe.unwrap();
        assert_eq!(a.model, "seedream5.5");
        assert_eq!(a.prompt, words);
        assert_eq!(a.call, "enhance:R02@aa11");
        assert_eq!(a.task, "task-9");
        assert_eq!(a.gp, UNKNOWN);
        assert_eq!(a.settings.get().unwrap()["ratio"], "auto_1k");
        let refs = a.references.get().unwrap();
        assert_eq!(
            (refs[0].from.as_str(), &refs[0].sha256),
            ("orig", &orig_sha)
        );
        assert_eq!(
            (
                refs[1].from.as_str(),
                refs[1].pose.as_str(),
                &refs[1].candidate
            ),
            ("look", "R01", &look)
        );
        let vs = a.layers.get().unwrap();
        assert_eq!(
            vs.iter().find(|v| v.layer == "global").unwrap().sha256,
            layers::history(&run, Some("global")).last().unwrap().sha256
        );
        assert!(a.own.get().is_some());
        // Filled once: a second fill finds nothing more.
        let again = recipe_fill(&run, true).unwrap();
        assert_eq!(again[0].filled, Vec::<String>::new());

        // The check: gp's version is all that is unknown, and the pictures
        // are there until the look's picture goes.
        let checked = recipe_check(&run);
        assert!(checked[0].recipe);
        assert_eq!(checked[0].unknown, vec!["paste", "gp"]);
        assert_eq!(checked[0].missing, Vec::<String>::new());
        fs::remove_file(picture(&run, "R01", &look)).unwrap();
        let checked = recipe_check(&run);
        assert_eq!(checked[0].missing.len(), 1, "{:?}", checked[0].missing);
        assert!(checked[0].missing[0].contains("@look: pose R01"));
        // The run's kept copy of the bytes counts as having it.
        fs::create_dir_all(run.join("kept")).unwrap();
        fs::write(run.join("kept").join(format!("{look}.png")), "R01, drawn").unwrap();
        assert_eq!(recipe_check(&run)[0].missing, Vec::<String>::new());
        // The original's own frame is named by hash and never looked for.
        assert!(!run.join("kept").join(format!("{orig_sha}.png")).exists());
    }

    /// GitHub issue 114: a prune keeps the look an approved picture was
    /// made with by the sha256 its recipe recorded, where the run's times
    /// alone would have kept a newer candidate of the look's pose; and the
    /// earlier picture a pose was made with as `@own`, and the one it sends
    /// as `@own` next, stay too.
    #[test]
    fn a_prune_keeps_the_pictures_a_recipe_names() {
        let d = tempfile::tempdir().unwrap();
        let (run, tags) = recipe_run(d.path());
        // R01: three candidates, the third approved. R02's approved picture
        // was made with the first as its look, after the second was made.
        let mut r1 = Vec::new();
        for n in 1..=3 {
            let (f, _) = pic(d.path(), &format!("R01, try {n}"));
            r1.push(
                add_candidate(&run, "R01", &f, &made("Draw him."))
                    .unwrap()
                    .sha256,
            );
        }
        let words = crate::layers::prompt(&run, "R02", &tags).unwrap().text;
        let sent = sent_for(&run, d.path(), &r1[0], &tags, &words);
        let (f, _) = pic(d.path(), "R02, drawn");
        let m = Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: &words,
            refs: tags.clone(),
        };
        add_candidate_sent(&run, "R02", &f, &m, Some(&sent)).unwrap();
        approve(&run, "R02", None).unwrap();
        approve(&run, "R01", Some(&r1[2])).unwrap();
        let p = prune(&run, 0, false).unwrap();
        let goes: Vec<&str> = p.goes.iter().map(|g| g.sha256.as_str()).collect();
        assert_eq!(goes, vec![r1[1].as_str()], "{p:?}");
        assert!(
            p.in_use
                .iter()
                .any(|u| u.sha256 == r1[0] && u.why.contains("R02's approved picture")),
            "{:?}",
            p.in_use
        );

        // R03, a look anchor made again with its own earlier picture as
        // @own: that picture stays, by the recipe.
        let mut r3 = Vec::new();
        for n in 1..=2 {
            let (f, _) = pic(d.path(), &format!("R03, try {n}"));
            r3.push(
                add_candidate(&run, "R03", &f, &made("Draw him."))
                    .unwrap()
                    .sha256,
            );
        }
        approve(&run, "R03", Some(&r3[0])).unwrap();
        fs::write(refs_path(&run, "R03"), r#"{"own":true}"#).unwrap();
        assert!(own_on(&run, "R03"));
        assert_eq!(own_picture(&run, "R03"), Some(picture(&run, "R03", &r3[0])));
        let mut open = read(&run, "R03").unwrap();
        open.approved = false;
        write(&run, &open).unwrap();
        let own = sent_ref(
            &run,
            "R03",
            "own",
            &picture(&run, "R03", &r3[0]),
            &r3[0],
            None,
        );
        assert_eq!(
            (own.from.as_str(), own.pose.as_str(), &own.candidate),
            ("own", "R03", &r3[0])
        );
        let (f, _) = pic(d.path(), "R03, try 3");
        let sent = Sent {
            references: vec![own],
            ..Sent::default()
        };
        let c = add_candidate_sent(&run, "R03", &f, &made("Draw him."), Some(&sent)).unwrap();
        approve(&run, "R03", Some(&c.sha256)).unwrap();
        fs::write(refs_path(&run, "R03"), r#"{"own":false}"#).unwrap();
        let p = prune(&run, 0, true).unwrap();
        let gone: Vec<(&str, &str)> = p
            .goes
            .iter()
            .map(|g| (g.cell.as_str(), g.sha256.as_str()))
            .collect();
        assert_eq!(gone, vec![("R01", r1[1].as_str()), ("R03", r3[1].as_str())]);
        assert!(picture(&run, "R03", &r3[0]).is_file());
        assert!(
            p.in_use
                .iter()
                .any(|u| u.sha256 == r3[0] && u.why.contains("@own"))
        );
        // A pose with no picked picture has none of its own to send.
        assert!(own_picture(&run, "R02").is_some());
        let mut never = read(&run, "R02").unwrap();
        never.picked.clear();
        write(&run, &never).unwrap();
        assert_eq!(own_picture(&run, "R02"), None);
    }

    /// GitHub issue 129: the pose tools make a home that has no run
    /// folder of a theme from the pose run the theme's source keeps, and
    /// say so once. The home then shows the pose approved with its picked
    /// picture, a second call says nothing of it. The home is linked to
    /// the source (GitHub issue 141), so an approval that changes the
    /// record writes the source's, the one copy, and says so.
    #[test]
    fn the_pose_tools_make_a_home_from_the_source_and_say_what_is_home_only() {
        let d = tempfile::tempdir().unwrap();
        let (run, _) = baker(&d.path().join("made"));
        let picked = read(&run, "R01").unwrap().picked;
        // The source's copy, as an approval lands it.
        let games = d.path().join("games");
        let source = source_run(&games.join("hilltop/themes/chalk-src"));
        fs::create_dir_all(source.join("kept")).unwrap();
        fs::create_dir_all(source.join("sheets")).unwrap();
        fs::create_dir_all(source.join("poses")).unwrap();
        for f in [
            "poses/R01.toml",
            "poses/R01.candidates.jsonl",
            "sheets/sheets.json",
        ] {
            fs::copy(run.join(f), source.join(f)).unwrap();
        }
        fs::copy(
            picture(&run, "R01", &picked),
            source.join("kept").join(format!("{picked}.png")),
        )
        .unwrap();
        let home = d.path().join("home");
        let config = crate::Config {
            gp: PathBuf::from("gp"),
            repo: home.clone(),
            work: home.join("work"),
            home: home.clone(),
            rom: None,
            assets: None,
            games: Some(games),
            worker_games: None,
        };
        let args = |sha: Option<&str>| PoseArgs {
            game: "hilltop".into(),
            theme: "chalk".into(),
            cell: "R01".into(),
            sha256: sha.map(str::to_owned),
        };
        let v = show_tool(&config, args(None)).unwrap().json;
        assert_eq!(v["approved"], true, "{v}");
        assert!(
            v["seeded"]
                .as_str()
                .unwrap()
                .contains("was made from the theme's source"),
            "{v}"
        );
        let home_run = run_dir(&home, "hilltop", "chalk");
        assert!(picture(&home_run, "R01", &picked).is_file());
        assert_eq!(read(&home_run, "R01"), read(&source, "R01"));
        let v = show_tool(&config, args(None)).unwrap().json;
        assert_eq!(v.get("seeded"), None);
        assert_eq!(linked_source(&home_run), Some(source.clone()));
        assert!(!home_run.join("poses/R01.toml").exists());
        // Another candidate approved: a change of the source's record.
        let pic = d.path().join("b.png");
        fs::write(&pic, b"second").unwrap();
        let c = add_candidate(&home_run, "R01", &pic, &made(APPROVED)).unwrap();
        let mut open = read(&home_run, "R01").unwrap();
        open.approved = false;
        write(&home_run, &open).unwrap();
        let v = approve_tool(&config, args(Some(&c.sha256))).unwrap().json;
        assert_eq!(v.get("home_only"), None, "{v}");
        assert!(v["in_source"].as_str().unwrap().contains("a commit"), "{v}");
        assert_eq!(read(&source, "R01").unwrap().picked, c.sha256);
        // A hash cut for a line, on a character's edge.
        assert_eq!(sha12(&"a".repeat(64)), "a".repeat(12));
        assert_eq!(sha12("é".repeat(20).as_str()), "é".repeat(12));
        assert_eq!(sha12(""), "");
    }
}
