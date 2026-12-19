//! The one picture record (GitHub issue 206): a picture a theme draws in a
//! sprite's place, whether a call to an image model made it from the
//! original's frame (a pose), a call made it from words alone, gp drew it,
//! steps derived it from other pictures or the theme adopted it as
//! shipped (an element).
//!
//! A pose's record (`pose-run/poses/CELL.toml`, `gp-pose 2`) and an
//! element's (`elements/ID.toml`, `gp-element 2`) are both this type. The
//! kind's name says only where the file is; what is in it is the same:
//!
//! - `id`: the cell or the element's name.
//! - `[draws]`: the sprites it stands for, by the kit's names only
//!   (`pictures`, or `parts` at their offsets), with the cell of the sheet
//!   it was laid out in. The sheets' cells are made from these
//!   ([`crate::sheets`]); `sheets.json` keeps only the sheets.
//! - `[next]`: a pose's next call: its words where they are not the
//!   approved ones, model, references, recipe and prompt layers.
//! - `[source]`: where its pixels came from, by kind: `enhance` (a call
//!   sent the original's frame and the references by hash: the call, task,
//!   model, gp's version, settings, paste, layers by version), `prompt`,
//!   `drawn`, `derived` or `adopted`.
//! - `[[step]]` and `[[output]]`: what turns the source into the theme's
//!   files, and the files with their hashes.
//! - `[approved]`: when, and the approved picture by its hash (a pose) or
//!   each output's hash (an element).
//! - `[kept]`, `[[turned_down]]`, `[unapproved]`: the owner's decisions.
//!
//! Each fact is held once: the approved prompt, references and time are
//! the source's, the picked picture is the approval's, and the pose's own
//! layers are `[next]`'s unless the approved ones differ. A pose's view
//! ([`crate::pose::Record`]) is made back from it with nothing lost
//! ([`Picture::pose`]); a pose whose copies of a fact disagree can't be
//! one record, and [`Picture::from_pose`] says which fact.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use gp_theme::record_format::{self, Kind};

use crate::element::{
    self, Adopted, ApprovedOutput, Class, Derived, Drawn, FitRule, Output, Prompt, ShownWith, Step,
};
use crate::pose::{
    ApprovedRecipe, Decision, Kept, LayerVersion, LookThen, Placed, PoseLayers, Recipe, Record,
    SentRef, TakenOff, TurnedDown,
};

/// A picture's record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    /// The cell (a pose) or the element's name, the file's name too.
    pub id: String,
    /// The scene of the theme's prompt layers it belongs to, or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene: String,
    /// A person's words about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What the picture is to the theme, where the source does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    /// The sprites it stands for, by the kit's names, and its cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draws: Option<Draws>,
    /// A pose's next call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Next>,
    /// Where its pixels came from; none for a picture not made yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, rename = "step", skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Output>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown_with: Vec<ShownWith>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<FitRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Keep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turned_down: Vec<TurnedDown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unapproved: Option<TakenOff>,
    /// What a person did to the picture by hand after the call that made
    /// it, oldest first (GitHub issue 298). With one, the picture is not
    /// what its source's call made: the call's facts stay as they were,
    /// and the last step's hash is the picture's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hand: Vec<Hand>,
    /// Fields a gp that does not know them keeps and writes back, and
    /// does not refuse (GitHub issue 298). A fact a record may lack goes
    /// here first, so a gp one release older still reads the record.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub optional: Map<String, Value>,
}

/// A step a person took on a picture by hand, after its call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hand {
    pub step: HandStep,
    /// The picture after the step, by its hash.
    pub sha256: String,
    /// The picture before it, by its hash; none for one with no picture
    /// before (an upload of the first).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    /// When, in ms since the epoch.
    pub at_ms: u64,
    /// Who: `owner` or `agent`.
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// What a hand step was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandStep {
    /// A region of the picture changed in an editor.
    Edited,
    /// A file put in its place.
    Uploaded,
    /// Its pixels moved to the game's grid or palette.
    Snapped,
    /// Moved and scaled in its box.
    Nudged,
}

impl HandStep {
    /// The step a candidate's origin names (`edited`, `uploaded`,
    /// `snapped`, `nudge`); none for a call's candidate, whose origin is
    /// empty, or an origin this gp does not know.
    pub fn of_origin(origin: &str) -> Option<HandStep> {
        match origin {
            "edited" => Some(HandStep::Edited),
            "uploaded" => Some(HandStep::Uploaded),
            "snapped" => Some(HandStep::Snapped),
            "nudge" => Some(HandStep::Nudged),
            _ => None,
        }
    }
}

/// Where a picture's pixels came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum Source {
    /// A paid call sent the original's frame and references (a pose).
    Enhance(Enhance),
    /// A paid call to an image model from words.
    Prompt(Prompt),
    /// Drawn by gp from a closed list of shapes.
    Drawn(Drawn),
    /// Made from other pictures by the steps alone.
    Derived(Derived),
    /// A file the theme ships that gp cannot make again.
    Adopted(Adopted),
}

impl Source {
    /// The kind's name, as the record writes it.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Enhance(_) => "enhance",
            Source::Prompt(_) => "prompt",
            Source::Drawn(_) => "drawn",
            Source::Derived(_) => "derived",
            Source::Adopted(_) => "adopted",
        }
    }

    fn of_element(s: &element::Source) -> Source {
        match s {
            element::Source::Prompt(p) => Source::Prompt(p.clone()),
            element::Source::Drawn(d) => Source::Drawn(d.clone()),
            element::Source::Derived(d) => Source::Derived(d.clone()),
            element::Source::Adopted(a) => Source::Adopted(a.clone()),
        }
    }
}

/// All that made a pose's approved picture: the call that sent the
/// original's frame and its references. Every field of a pose's
/// `[approved_recipe]` but those another table holds: the candidate is
/// the approval's picture and the time the approval's, while the pose is
/// approved, and the pose's own layers are `[next]`'s unless they differ.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enhance {
    /// The candidate it was, while no approval names it (an approval
    /// taken off).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub candidate: String,
    pub model: String,
    /// The model's own version where the service names one, else the
    /// service's API version and the model (`runway 2024-11-06
    /// seedream5.5`): what a regenerate holds the model to (GitHub issue
    /// 179). Left out when nothing recorded it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_version: String,
    /// The seed the call sent, where the model takes one; left out when
    /// none was sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// The words the call sent, whole.
    pub prompt: String,
    /// The paid call in the run's ledger, by its key.
    pub call: String,
    /// The service's task for that call.
    pub task: String,
    /// gp's version when the candidate was made.
    pub gp: String,
    pub made_ms: Kept<u64>,
    /// When it was approved, while no approval holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_ms: Option<u64>,
    pub outline: Kept<f64>,
    pub figure_box: Kept<[u32; 4]>,
    pub settings: Kept<BTreeMap<String, String>>,
    pub paste: Kept<Placed>,
    /// Each input sent, by its hash and what it was.
    pub references: Kept<Vec<SentRef>>,
    pub layers: Kept<Vec<LayerVersion>>,
    /// The pose's own parts then, where they are not `[next]`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<Kept<PoseLayers>>,
}

/// A pose's next call.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Next {
    /// The whole prompt it sends; left out, the approved one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    #[serde(default)]
    pub recipe: Recipe,
    /// The picked candidate, while no approval names it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picked: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copied_from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copied_sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_box: Option<[u32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<PoseLayers>,
}

/// The approval: when, and what by its hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub at_ms: u64,
    /// gp's version that wrote an element's approval; a pose's is its
    /// source's `gp`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gp: String,
    /// A pose's approved picture, by its sha256.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// An element's outputs as approved, by their sha256.
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<ApprovedOutput>,
}

/// The decision that the approved pictures stay as they are: who, when
/// and why, and for a pose what it was decided against.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    pub by: String,
    pub at: String,
    pub why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<LookThen>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerVersion>,
}

/// What a picture stands for: the sprites by the kit's names, and the cell
/// of the sheet it was laid out in (its place, size, slot, label and
/// words), as `gp theme sheet` wrote it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Draws {
    /// The sheet the cell is in.
    pub sheet: String,
    /// The sprites, by the kit's names, one picture each (or a few, where
    /// an older sheet listed them so).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pictures: Option<Vec<Names>>,
    /// The sprites, by the kit's names, at their offsets in one picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<Part>>,
    /// The rest of the cell as the sheet laid it out.
    #[serde(flatten)]
    pub cell: Map<String, Value>,
}

/// A sprite by the kit's name, or a few of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Names {
    One(String),
    Several(Vec<String>),
}

/// A sprite at its offset in a picture of several.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub at: [i64; 2],
    /// Drawn mirrored left to right in the picture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    pub picture: String,
}

impl Draws {
    /// The draws of cell `cell` (a sheets.json cell, with its `cell` id)
    /// in sheet `sheet`.
    pub fn from_cell(sheet: &str, cell: &Value) -> Option<Draws> {
        let mut m = cell.as_object()?.clone();
        m.remove("cell");
        let pictures = match m.remove("pictures") {
            Some(v) => Some(serde_json::from_value(v).ok()?),
            None => None,
        };
        let parts = match m.remove("parts") {
            Some(v) => Some(serde_json::from_value(v).ok()?),
            None => None,
        };
        Some(Draws {
            sheet: sheet.to_owned(),
            pictures,
            parts,
            cell: m,
        })
    }

    /// The cell of the sheets' plan it is, for cell `id`.
    pub fn cell(&self, id: &str) -> Value {
        let mut m = self.cell.clone();
        m.insert("cell".to_owned(), Value::String(id.to_owned()));
        if let Some(p) = &self.pictures {
            m.insert("pictures".to_owned(), serde_json::json!(p));
        }
        if let Some(p) = &self.parts {
            m.insert("parts".to_owned(), serde_json::json!(p));
        }
        Value::Object(m)
    }

    /// The sprites it stands for, by the kit's names, in order.
    pub fn sprites(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for p in self.pictures.iter().flatten() {
            match p {
                Names::One(n) => out.push(n),
                Names::Several(v) => out.extend(v.iter().map(String::as_str)),
            }
        }
        for p in self.parts.iter().flatten() {
            out.push(&p.picture);
        }
        out
    }
}

impl From<&Decision> for Keep {
    fn from(d: &Decision) -> Keep {
        Keep {
            by: d.by.clone(),
            at: d.at.clone(),
            why: d.why.clone(),
            picture: d.picture.clone(),
            look: d.look.clone(),
            looks: d.looks.clone(),
            layers: d.layers.clone(),
        }
    }
}

impl From<&Keep> for Decision {
    fn from(k: &Keep) -> Decision {
        Decision {
            by: k.by.clone(),
            at: k.at.clone(),
            why: k.why.clone(),
            picture: k.picture.clone(),
            look: k.look.clone(),
            looks: k.looks.clone(),
            layers: k.layers.clone(),
        }
    }
}

fn tags(refs: &[SentRef]) -> Vec<String> {
    refs.iter().map(|r| r.tag.clone()).collect()
}

impl Picture {
    /// A pose's record as a picture record, with its `[draws]`. Refused,
    /// naming the fact, when two copies of one fact in it disagree: then
    /// it can't be held once, and the pose stays a version 1 record.
    pub fn from_pose(r: &Record, draws: Option<Draws>) -> Result<Picture, String> {
        let cell = &r.cell;
        let ar = r.approved_recipe.as_ref();
        match ar {
            Some(a) => {
                if r.approved_prompt != a.prompt {
                    return Err(format!(
                        "{cell}: its approved_prompt and its approved recipe's prompt differ"
                    ));
                }
                let refs_agree = match &a.references {
                    Kept::Is(v) => tags(v) == r.approved_refs,
                    Kept::Not(_) => r.approved_refs.is_empty(),
                };
                if !refs_agree {
                    return Err(format!(
                        "{cell}: its approved_refs and its approved recipe's references differ"
                    ));
                }
                if r.approved_ms != a.approved_ms {
                    return Err(format!(
                        "{cell}: its approved_ms ({}) and its approved recipe's ({}) differ",
                        r.approved_ms, a.approved_ms
                    ));
                }
                if r.approved && a.candidate != r.picked {
                    return Err(format!(
                        "{cell}: it is approved with picture {} and its approved recipe names {}",
                        r.picked, a.candidate
                    ));
                }
            }
            None => {
                if !r.approved_prompt.is_empty() || !r.approved_refs.is_empty() {
                    return Err(format!(
                        "{cell}: it has an approved prompt or references and no approved recipe"
                    ));
                }
                if !r.approved && r.approved_ms != 0 {
                    return Err(format!(
                        "{cell}: it is not approved, has no approved recipe and keeps an approved_ms"
                    ));
                }
            }
        }
        let source = ar.map(|a| {
            Source::Enhance(Enhance {
                candidate: if r.approved {
                    String::new()
                } else {
                    a.candidate.clone()
                },
                model: a.model.clone(),
                model_version: a.model_version.clone(),
                seed: a.seed,
                prompt: a.prompt.clone(),
                call: a.call.clone(),
                task: a.task.clone(),
                gp: a.gp.clone(),
                made_ms: a.made_ms.clone(),
                approved_ms: (!r.approved).then_some(a.approved_ms),
                outline: a.outline.clone(),
                figure_box: a.figure_box.clone(),
                settings: a.settings.clone(),
                paste: a.paste.clone(),
                references: a.references.clone(),
                layers: a.layers.clone(),
                own: match (&a.own, &r.layers) {
                    (Kept::Is(o), Some(l)) if o == l => None,
                    (o, _) => Some(o.clone()),
                },
            })
        });
        let prompt = match &source {
            Some(Source::Enhance(e)) if e.prompt == r.prompt => None,
            _ => Some(r.prompt.clone()),
        };
        Ok(Picture {
            id: cell.clone(),
            draws,
            next: Some(Next {
                prompt,
                model: r.model.clone(),
                refs: r.refs.clone(),
                recipe: r.recipe.clone(),
                picked: if r.approved {
                    String::new()
                } else {
                    r.picked.clone()
                },
                character: r.character.clone(),
                copied_from: r.copied_from.clone(),
                copied_sha256: r.copied_sha256.clone(),
                person_sha256: r.person_sha256.clone(),
                figure_box: r.figure_box,
                layers: r.layers.clone(),
            }),
            source,
            approved: r.approved.then(|| Approval {
                at_ms: r.approved_ms,
                gp: String::new(),
                picture: r.picked.clone(),
                outputs: Vec::new(),
            }),
            kept: r.kept.as_ref().map(Keep::from),
            turned_down: r.turned_down.clone(),
            unapproved: r.unapproved.clone(),
            ..Picture::default()
        })
    }

    /// Whether it is a pose's: it has a next call.
    pub fn is_pose(&self) -> bool {
        self.next.is_some()
    }

    /// The pose's view of it, every copy of a fact filled from the one
    /// held. None for a picture that is no pose's (an element's, or a
    /// cell's draws with nothing made yet); an error for one that can't
    /// be a pose's.
    pub fn pose(&self) -> Option<Result<Record, String>> {
        let n = self.next.as_ref()?;
        Some(self.pose_of(n))
    }

    fn pose_of(&self, n: &Next) -> Result<Record, String> {
        let id = &self.id;
        let e = match &self.source {
            None => None,
            Some(Source::Enhance(e)) => Some(e),
            Some(other) => {
                return Err(format!(
                    "{id}: a pose's source is enhance, and this one is {}",
                    other.kind()
                ));
            }
        };
        if !self.steps.is_empty() || !self.outputs.is_empty() {
            return Err(format!("{id}: a pose's record has no steps or outputs"));
        }
        let approved = self.approved.is_some();
        if approved && !n.picked.is_empty() {
            return Err(format!(
                "{id}: it is approved and its next call names a picked picture too"
            ));
        }
        let picked = match &self.approved {
            Some(a) => a.picture.clone(),
            None => n.picked.clone(),
        };
        let approved_ms = match (&self.approved, e) {
            (Some(a), _) => a.at_ms,
            (None, Some(e)) => e.approved_ms.unwrap_or(0),
            (None, None) => 0,
        };
        let approved_recipe = match e {
            None => None,
            Some(e) => Some(ApprovedRecipe {
                candidate: if approved {
                    picked.clone()
                } else {
                    e.candidate.clone()
                },
                model: e.model.clone(),
                model_version: e.model_version.clone(),
                seed: e.seed,
                prompt: e.prompt.clone(),
                call: e.call.clone(),
                task: e.task.clone(),
                gp: e.gp.clone(),
                made_ms: e.made_ms.clone(),
                approved_ms,
                outline: e.outline.clone(),
                figure_box: e.figure_box.clone(),
                settings: e.settings.clone(),
                paste: e.paste.clone(),
                references: e.references.clone(),
                layers: e.layers.clone(),
                own: match &e.own {
                    Some(o) => o.clone(),
                    None => Kept::Is(n.layers.clone().ok_or_else(|| {
                        format!("{id}: its approved own layers are its next's, and it has none")
                    })?),
                },
            }),
        };
        let prompt = match (&n.prompt, e) {
            (Some(p), _) => p.clone(),
            (None, Some(e)) => e.prompt.clone(),
            (None, None) => {
                return Err(format!(
                    "{id}: its next prompt is the approved one, and it has no source"
                ));
            }
        };
        Ok(Record {
            cell: id.clone(),
            prompt,
            model: n.model.clone(),
            refs: n.refs.clone(),
            recipe: n.recipe.clone(),
            picked,
            approved,
            character: n.character.clone(),
            copied_from: n.copied_from.clone(),
            copied_sha256: n.copied_sha256.clone(),
            person_sha256: n.person_sha256.clone(),
            approved_ms,
            approved_prompt: e.map(|e| e.prompt.clone()).unwrap_or_default(),
            approved_refs: match e.map(|e| &e.references) {
                Some(Kept::Is(v)) => tags(v),
                _ => Vec::new(),
            },
            approved_recipe,
            figure_box: n.figure_box,
            layers: n.layers.clone(),
            kept: self.kept.as_ref().map(Decision::from),
            unapproved: self.unapproved.clone(),
            turned_down: self.turned_down.clone(),
        })
    }

    /// An element's record as a picture record.
    pub fn from_element(r: &element::Record) -> Picture {
        Picture {
            id: r.id.clone(),
            scene: r.scene.clone(),
            note: r.note.clone(),
            class: r.class,
            draws: None,
            next: None,
            source: Some(Source::of_element(&r.source)),
            steps: r.steps.clone(),
            outputs: r.outputs.clone(),
            shown_with: r.shown_with.clone(),
            fit: r.fit,
            approved: r.approved.as_ref().map(|a| Approval {
                at_ms: a.at_ms,
                gp: a.gp.clone(),
                picture: String::new(),
                outputs: a.outputs.clone(),
            }),
            kept: r.kept.as_ref().map(|k| Keep {
                by: k.by.clone(),
                at: k.at.clone(),
                why: k.why.clone(),
                ..Keep::default()
            }),
            turned_down: r.turned_down.clone(),
            unapproved: None,
            hand: r.hand.clone(),
            optional: r.optional.clone(),
        }
    }

    /// The last step a person took on it by hand: with one, its pixels
    /// are not what its source's call made.
    pub fn by_hand(&self) -> Option<&Hand> {
        self.hand.last()
    }

    /// The element's view of it, or why it is not an element's: a pose's
    /// parts, or a source an element has not.
    pub fn element(&self) -> Result<element::Record, String> {
        let id = &self.id;
        if self.next.is_some() || self.unapproved.is_some() {
            return Err(format!("{id}: it is a pose's record, not an element's"));
        }
        if self.draws.is_some() {
            return Err(format!("{id}: an element's record has no [draws]"));
        }
        let source = match &self.source {
            Some(Source::Prompt(p)) => element::Source::Prompt(p.clone()),
            Some(Source::Drawn(d)) => element::Source::Drawn(d.clone()),
            Some(Source::Derived(d)) => element::Source::Derived(d.clone()),
            Some(Source::Adopted(a)) => element::Source::Adopted(a.clone()),
            Some(Source::Enhance(_)) => {
                return Err(format!("{id}: its source is enhance, a pose's"));
            }
            None => return Err(format!("{id}: it has no source")),
        };
        if let Some(a) = &self.approved
            && !a.picture.is_empty()
        {
            return Err(format!(
                "{id}: an element's approval names its outputs, not one picture"
            ));
        }
        if let Some(k) = &self.kept
            && (!k.picture.is_empty()
                || !k.look.is_empty()
                || !k.looks.is_empty()
                || !k.layers.is_empty())
        {
            return Err(format!(
                "{id}: an element's [kept] says who, when and why, and nothing of a pose's"
            ));
        }
        Ok(element::Record {
            id: id.clone(),
            scene: self.scene.clone(),
            note: self.note.clone(),
            class: self.class,
            source,
            steps: self.steps.clone(),
            outputs: self.outputs.clone(),
            shown_with: self.shown_with.clone(),
            fit: self.fit,
            approved: self.approved.as_ref().map(|a| element::Approved {
                at_ms: a.at_ms,
                gp: a.gp.clone(),
                outputs: a.outputs.clone(),
            }),
            kept: self.kept.as_ref().map(|k| element::Kept {
                by: k.by.clone(),
                at: k.at.clone(),
                why: k.why.clone(),
            }),
            turned_down: self.turned_down.clone(),
            hand: self.hand.clone(),
            optional: self.optional.clone(),
        })
    }
}

/// A pose's record file's text read as its picture record: version 2 as
/// it is, version 1 as the pose it was (with no `[draws]`).
pub fn read_pose_text(text: &str) -> Result<Picture, String> {
    let (n, t) = record_format::toml_table(Kind::Pose, text)?;
    if n == 1 {
        let r: Record = t
            .try_into()
            .map_err(|e| e.to_string().trim_end().to_owned())?;
        return Picture::from_pose(&r, None).or_else(|_| {
            // Its copies disagree: it reads as the pose it is, with the
            // facts as the approved recipe holds them.
            let mut r = r;
            if let Some(a) = &r.approved_recipe {
                r.approved_prompt.clone_from(&a.prompt);
                r.approved_ms = a.approved_ms;
                if let Kept::Is(v) = &a.references {
                    r.approved_refs = tags(v);
                }
            }
            Picture::from_pose(&r, None)
        });
    }
    t.try_into::<Picture>()
        .map_err(|e| e.to_string().trim_end().to_owned())
}

/// A pose's record file's text read as the pose: None for a picture with
/// no pose made yet (only its `[draws]`).
pub fn read_pose(text: &str) -> Result<Option<Record>, String> {
    let (n, t) = record_format::toml_table(Kind::Pose, text)?;
    if n == 1 {
        return t
            .try_into::<Record>()
            .map(Some)
            .map_err(|e| e.to_string().trim_end().to_owned());
    }
    let p: Picture = t
        .try_into()
        .map_err(|e| e.to_string().trim_end().to_owned())?;
    p.pose().transpose()
}

/// A pose's record file's text for `r`, keeping the `[draws]` of the file
/// as it was (`was`, its text, if any): the picture record, or the
/// version 1 pose where two copies of a fact in `r` disagree.
pub fn pose_text(r: &Record, was: Option<&str>) -> Result<String, String> {
    // What the pose's view does not hold stays as the file had it: its
    // cell, its hand steps and its optional fields.
    let had = was
        .and_then(|t| record_format::toml_table(Kind::Pose, t).ok())
        .filter(|(n, _)| *n >= 2)
        .and_then(|(_, t)| t.try_into::<Picture>().ok())
        .unwrap_or_default();
    match Picture::from_pose(r, had.draws) {
        Ok(mut p) => {
            p.hand = had.hand;
            p.optional = had.optional;
            record_format::toml_text(Kind::Pose, &p)
        }
        Err(_) => record_format::toml_text_of(Kind::Pose, 1, r),
    }
}

/// A picture record's text, its format line naming the kind of file it
/// is in (`gp-pose 2` or `gp-element 2`).
pub fn text(kind: Kind, p: &Picture) -> Result<String, String> {
    record_format::toml_text(kind, p)
}

/// A picture record's text with one more hand step, for a pose's file or
/// an element's (`kind`). The step's `from` is the picture before it: the
/// last hand step's, when the caller gives none.
pub fn with_hand(kind: Kind, text: &str, mut step: Hand) -> Result<String, String> {
    let (n, t) = record_format::toml_table(kind, text)?;
    if n < 2 {
        return Err("a version 1 record has no hand steps: migrate it first".to_owned());
    }
    let mut p: Picture = t
        .try_into()
        .map_err(|e| e.to_string().trim_end().to_owned())?;
    if step.from.is_empty()
        && let Some(last) = p.hand.last()
    {
        step.from.clone_from(&last.sha256);
    }
    p.hand.push(step);
    record_format::toml_text(kind, &p)
}

/// A pose's version 1 record text rewritten as the picture record, with
/// its cell's `[draws]`. None when it is version 2 already; an error,
/// naming the fact, when its copies of a fact disagree.
pub fn migrate_pose_text(text: &str, draws: Option<Draws>) -> Result<Option<String>, String> {
    let (n, t) = record_format::toml_table(Kind::Pose, text)?;
    if n >= 2 {
        return Ok(None);
    }
    let r: Record = t
        .try_into()
        .map_err(|e| e.to_string().trim_end().to_owned())?;
    let p = Picture::from_pose(&r, draws)?;
    let out = record_format::toml_text(Kind::Pose, &p)?;
    // Read back, it must be the same pose.
    match read_pose(&out)? {
        Some(back) if back == r => Ok(Some(out)),
        _ => Err(format!(
            "{}: written as a picture record it does not read back as the same pose",
            r.cell
        )),
    }
}

/// An element's version 1 record text rewritten as the picture record.
/// None when it is version 2 already.
pub fn migrate_element_text(text: &str) -> Result<Option<String>, String> {
    let (n, _) = record_format::toml_table(Kind::Element, text)?;
    if n >= 2 {
        return Ok(None);
    }
    let r = element::from_text(text)?;
    let out = element::to_text(&r)?;
    match element::from_text(&out) {
        Ok(back) if back == r => Ok(Some(out)),
        _ => Err(format!(
            "{}: written as a picture record it does not read back as the same element",
            r.id
        )),
    }
}

/// A picture with only its `[draws]`: a cell of the sheets with nothing
/// made for it yet.
pub fn draws_only(id: &str, draws: Draws) -> Picture {
    Picture {
        id: id.to_owned(),
        draws: Some(draws),
        ..Picture::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approved_pose() -> Record {
        let layers = PoseLayers {
            scene: "room".into(),
            character: "hop".into(),
            pose: "He waves.".into(),
            ..PoseLayers::default()
        };
        Record {
            cell: "R01".into(),
            prompt: "@orig is a frog. He waves.".into(),
            model: "seedream5.5".into(),
            refs: vec!["orig".into(), "outline".into()],
            recipe: Recipe::default(),
            picked: "ab".repeat(32),
            approved: true,
            approved_ms: 7,
            approved_prompt: "@orig is a frog. He waves.".into(),
            approved_refs: vec!["orig".into()],
            approved_recipe: Some(ApprovedRecipe {
                candidate: "ab".repeat(32),
                model: "seedream5.5".into(),
                model_version: "runway 2024-11-06 seedream5.5".into(),
                seed: Some(41),
                prompt: "@orig is a frog. He waves.".into(),
                call: "enhance:R01@1".into(),
                task: "t".into(),
                gp: "0.1.0".into(),
                made_ms: Kept::Is(5),
                approved_ms: 7,
                outline: Kept::Is(0.5),
                figure_box: Kept::none(),
                settings: Kept::Is(BTreeMap::from([("ratio".into(), "auto".into())])),
                paste: Kept::unknown(),
                references: Kept::Is(vec![SentRef {
                    tag: "orig".into(),
                    sha256: "cd".repeat(32),
                    from: "orig".into(),
                    ..SentRef::default()
                }]),
                layers: Kept::Is(vec![LayerVersion {
                    layer: "global".into(),
                    sha256: "ef".repeat(32),
                }]),
                own: Kept::Is(layers.clone()),
            }),
            layers: Some(layers),
            ..Record::default()
        }
    }

    fn cell() -> Value {
        serde_json::json!({
            "cell": "R01", "slot": "entity.player", "label": "wave", "pose": "waving",
            "size": [16, 16], "frames": [], "frame_names": [], "rect": [0, 0, 64, 64],
            "parts": [{"at": [0, 0], "picture": "sprite-hop-01"}, {"at": [16, 0], "picture": "sprite-hop-02"}]
        })
    }

    #[test]
    fn a_pose_is_one_picture_record_with_each_fact_once_and_reads_back_the_same() {
        let r = approved_pose();
        let draws = Draws::from_cell("sheet-01", &cell());
        let p = Picture::from_pose(&r, draws).unwrap();
        let t = text(Kind::Pose, &p).unwrap();
        assert!(t.starts_with("format = \"gp-pose 2\"\n"), "{t}");
        // The prompt once, the picture once, the time once.
        assert_eq!(t.matches("He waves.\"").count(), 2, "{t}"); // the prompt, and the pose line
        assert_eq!(t.matches(&"ab".repeat(32)).count(), 1, "{t}");
        assert!(
            !t.contains("approved_prompt") && !t.contains("approved_refs"),
            "{t}"
        );
        assert_eq!(read_pose(&t).unwrap().unwrap(), r);
        let back: Picture = read_pose_text(&t).unwrap();
        assert_eq!(back.draws.unwrap().cell("R01"), cell());
    }

    #[test]
    fn a_pose_whose_copies_disagree_stays_a_version_one_record() {
        let mut r = approved_pose();
        r.approved_prompt = "other words".into();
        assert!(
            Picture::from_pose(&r, None)
                .unwrap_err()
                .contains("approved_prompt")
        );
        let t = pose_text(&r, None).unwrap();
        assert!(t.starts_with("format = \"gp-pose 1\"\n"), "{t}");
        assert_eq!(read_pose(&t).unwrap().unwrap(), r);
    }

    #[test]
    fn an_unapproved_pose_keeps_its_candidate_and_time_in_its_source() {
        let mut r = approved_pose();
        r.approved = false;
        r.picked = "99".repeat(32);
        let p = Picture::from_pose(&r, None).unwrap();
        assert!(p.approved.is_none());
        let t = text(Kind::Pose, &p).unwrap();
        assert_eq!(read_pose(&t).unwrap().unwrap(), r);
    }

    #[test]
    fn a_write_keeps_the_draws_the_file_had() {
        let r = approved_pose();
        let first = text(
            Kind::Pose,
            &Picture::from_pose(&r, Draws::from_cell("s", &cell())).unwrap(),
        )
        .unwrap();
        let mut changed = r.clone();
        changed.prompt = "new words".into();
        let again = pose_text(&changed, Some(&first)).unwrap();
        assert!(again.contains("[draws]"), "{again}");
        assert_eq!(read_pose(&again).unwrap().unwrap(), changed);
    }

    #[test]
    fn a_cell_with_nothing_made_is_no_pose() {
        let p = draws_only("R02", Draws::from_cell("s", &cell()).unwrap());
        let t = text(Kind::Pose, &p).unwrap();
        assert_eq!(read_pose(&t).unwrap(), None);
    }

    #[test]
    fn a_version_one_pose_migrates_and_a_version_two_one_is_left() {
        let r = approved_pose();
        let one = record_format::toml_text_of(Kind::Pose, 1, &r).unwrap();
        let two = migrate_pose_text(&one, None).unwrap().unwrap();
        assert!(two.starts_with("format = \"gp-pose 2\"\n"));
        assert_eq!(migrate_pose_text(&two, None).unwrap(), None);
    }

    /// GitHub issue 298: a record says a hand step after its call, and
    /// keeps fields it does not know under `[optional]`, through a read
    /// and a write of the pose's view and of the element's.
    #[test]
    fn a_record_says_a_hand_step_and_keeps_optional_fields() {
        let hand = |step, sha: &str| Hand {
            step,
            sha256: sha.repeat(64),
            from: String::new(),
            at_ms: 7,
            by: "owner".into(),
            note: String::new(),
        };
        // An element's record: an edit, then a snap.
        let elem = "format = \"gp-element 2\"\nid = \"keg\"\n\n[source]\nkind = \"adopted\"\n\
                    why = \"hand\"\n\n[optional]\nshown = \"in the hall\"\nweight = 3\n";
        let one = with_hand(Kind::Element, elem, hand(HandStep::Edited, "a")).unwrap();
        let two = with_hand(Kind::Element, &one, hand(HandStep::Snapped, "b")).unwrap();
        let r = element::from_text(&two).unwrap();
        assert_eq!(r.hand.len(), 2);
        assert_eq!(r.hand[0].step, HandStep::Edited);
        // The snap's `from` is the edit's picture.
        assert_eq!(r.hand[1].from, "a".repeat(64));
        assert_eq!(r.optional["shown"], "in the hall");
        assert_eq!(r.optional["weight"], 3);
        // Written through the element's view, both are still there.
        let again = element::to_text(&r).unwrap();
        assert_eq!(again, two);
        assert!(again.contains("[[hand]]\nstep = \"edited\""), "{again}");
        let p = Picture::from_element(&r);
        assert_eq!(p.by_hand().unwrap().step, HandStep::Snapped);

        // A pose's record: its hand step and optional fields stay when
        // the pose's view writes it again.
        let r = approved_pose();
        let text = pose_text(&r, None).unwrap();
        let text = format!("{text}\n[optional]\nshown = true\n");
        let text = with_hand(Kind::Pose, &text, hand(HandStep::Uploaded, "c")).unwrap();
        let back = read_pose(&text).unwrap().unwrap();
        let written = pose_text(&back, Some(&text)).unwrap();
        assert_eq!(written, text);
        let p = read_pose_text(&written).unwrap();
        assert_eq!(p.hand[0].step, HandStep::Uploaded);
        assert_eq!(p.optional["shown"], true);

        // A step this gp does not know is refused by name; a field it
        // does not know outside `[optional]` still is.
        let bad = one.replace("\"edited\"", "\"painted\"");
        assert!(element::from_text(&bad).unwrap_err().contains("painted"));
        let bad = elem.replace("[optional]\nshown", "shown_again = 1\n\n[optional]\nshown");
        assert!(
            element::from_text(&bad)
                .unwrap_err()
                .contains("shown_again")
        );
        // A version 1 record has none.
        assert!(with_hand(Kind::Pose, "cell = \"A01\"\n", hand(HandStep::Edited, "a")).is_err());
    }
}
