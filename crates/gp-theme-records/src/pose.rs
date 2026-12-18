//! A pose's record as the pose editor works on it (docs/mechanic-page.md,
//! "The pose editor"), moved here from gp-mcp (GitHub issue 206, the first
//! half of 196). On disk a pose is a picture record ([`crate::picture`]):
//! [`Record`] is the view gp-mcp's and gp-cli's pose commands read and
//! change, and [`crate::picture::Picture::from_pose`] and
//! [`crate::picture::Picture::pose`] turn one into the other with nothing
//! lost. The run's files, links and calls stay in gp-mcp's `pose`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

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
    /// (`[layers]`; gp-mcp's `layers`): with them its next call sends the
    /// composed prompt, and `prompt` is only what it sent before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<PoseLayers>,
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
    pub layers: Vec<LayerVersion>,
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

/// The word a recipe keeps for what nothing recorded.
pub const UNKNOWN: &str = "unknown";

/// The word a recipe keeps where there was none (no figure box, no layers).
pub const NONE: &str = "none";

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
    pub layers: Kept<Vec<LayerVersion>>,
    /// The pose's own parts then; `none` for a whole prompt.
    pub own: Kept<PoseLayers>,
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

/// The first 12 characters of a sha256, for a line a person reads. A
/// record is a file a person may have edited, so the cut is made on a
/// character's edge: a hash that is no hex never stops a command.
pub fn sha12(s: &str) -> &str {
    match s.char_indices().nth(12) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// A pose's own part of its prompt, `[layers]` in its record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PoseLayers {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character: String,
    /// The pose sentence.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pose: String,
    /// The pose's own additions, sent last.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extra: String,
    /// The thing in this pose that the game draws itself (its glass):
    /// with a name, the pose sends the theme's `game_draws` words about it;
    /// empty, that part is not sent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub game_draws: String,
    /// Shared parts this pose doesn't send.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
    /// Shared parts this pose words for itself, by slot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub replace: BTreeMap<String, String>,
}

/// One shared layer a prompt was composed from, by the sha256 of its words
/// then: the `sha256` of that save in the layers' history
/// ([`Version::sha256`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerVersion {
    pub layer: String,
    pub sha256: String,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}
