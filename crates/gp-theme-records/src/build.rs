//! A theme's built files made from its records (GitHub issue 208):
//! art.txt, and the made-from and frame-check facts that were side files
//! beside it (made-from.txt, frame-checks.txt).
//!
//! Each line of a built file is one record's:
//!
//! - an actor's figure's `#+ sprite*` lines are made from the figure
//!   with the depths its behaviours add
//!   ([`crate::actor::figure_lines_with`]);
//! - a behaviour's `timed` or `#+ also` lines are made from it
//!   ([`crate::behaviour::lines`]);
//! - a room's lines (crate::room): a screen's `#+ room` section, the
//!   stage's `stage` and `stage_piece` lines, and the letters' and digits'
//!   lines in the room `text`;
//! - an actor's lines: the `pic`, `timed`, `also` and `#+` lines of the
//!   sprites it draws, and its lines of the side facts;
//! - the theme's own (its settings' `[build]`): the file's head, the
//!   `limit` line and the scenes, made from records
//!   (crate::theme_lines), and the lines no record can make yet, the
//!   exceptions.
//!
//! A note (`#` or a blank line) is the record's whose line follows it. A
//! record holds its lines in chunks ([`Chunk`]); the plan ([`Plan`]) keeps
//! the order: one entry a chunk, `KIND NAME`, the record's next chunk (or
//! for `figure NAME` and `behaviour NAME`, the lines made from it). A
//! chunk a record has past its entries goes after its last one, a figure
//! no entry names after the last figure, and a behaviour no entry names
//! after the last behaviour (else the last figure), so a line added to a
//! record lands beside its others.
//!
//! [`cut`] reads a built file into its records' chunks and the order;
//! [`assemble`] makes it again. A cut that does not assemble to the same
//! bytes is refused by its caller (`gp theme build --take`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::actor::{self, Actor, Figure};
use crate::behaviour::{self, Behaviour};
use crate::panel_lines::PANELS;
use crate::room::{self, Room};
use crate::theme_lines;

/// A built file of a theme made from its records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stream {
    /// `theme/art.txt`.
    Art,
    /// The made-from facts, once `theme/made-from.txt`.
    MadeFrom,
    /// The frame checks, once `theme/frame-checks.txt`.
    FrameChecks,
}

impl Stream {
    pub const ALL: [Stream; 3] = [Stream::Art, Stream::MadeFrom, Stream::FrameChecks];

    /// The file's name in the theme's `theme/` folder.
    pub fn file(self) -> &'static str {
        match self {
            Stream::Art => "art.txt",
            Stream::MadeFrom => "made-from.txt",
            Stream::FrameChecks => "frame-checks.txt",
        }
    }

    /// The side files: their facts are on the records, and no file of
    /// theirs is kept.
    pub fn is_side(self) -> bool {
        self != Stream::Art
    }
}

/// Lines a record holds of a built file, one after another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chunk {
    /// The lines, joined by line ends (no line end after the last).
    pub lines: String,
}

/// The theme's build plan, its settings' `[build]` (theme.toml).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// art.txt's order: one entry a line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art_order: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made_from_order: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub frame_checks_order: String,
    /// The theme's own lines of art.txt: those no record makes yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub art: Vec<Chunk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_from: Vec<Chunk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frame_checks: Vec<Chunk>,
    /// The set of the game's data layer the theme is built on
    /// (`GAME/data/SET.toml`, crate::data): the board's pictures of each
    /// pose of its version 2 actors (GitHub issue 296). Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    /// The theme's view (`THEME-src/views/NAME.toml`, crate::place): with
    /// one, the theme is on the new format and is drawn by place (GitHub
    /// issue 297). Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub view: String,
    /// The theme's own lines made from records (crate::theme_lines;
    /// GitHub issue 309), placed by the entries `head`, `limit` and
    /// `scenes`: art.txt's head, its `limit` line, its scenes, and the
    /// made-from facts' head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<crate::theme_lines::Head>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::theme_lines::Limit>,
    /// How a routine's actors are drawn: in a burst of light (GitHub issue
    /// 447) and at their places' sizes (GitHub issue 465). Placed by the
    /// entry `limit`, after its line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lit: Option<crate::theme_lines::Lit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stands: Option<crate::theme_lines::Stands>,
    #[serde(default, rename = "scene", skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<crate::theme_lines::Scene>,
    /// The bursts of particles the theme draws (GitHub issue 337), placed
    /// by the entry `emitters`.
    #[serde(default, rename = "emitter", skip_serializing_if = "Vec::is_empty")]
    pub emitters: Vec<crate::theme_lines::Emitter>,
    /// The layers that slide with the level's camera at rates of their own
    /// (GitHub issue 338), placed by the entry `far_layers`.
    #[serde(default, rename = "far_layer", skip_serializing_if = "Vec::is_empty")]
    pub far_layers: Vec<crate::theme_lines::FarLayer>,
    /// Where the levels' own pictures are clear for them (GitHub issue
    /// 359), placed by `far_layers` too.
    #[serde(default, rename = "sky", skip_serializing_if = "Vec::is_empty")]
    pub skies: Vec<crate::theme_lines::Sky>,
    /// The theme's panels (GitHub issue 339), placed by the entry `panels`.
    #[serde(default, rename = "panel", skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<crate::panel_lines::Panel>,
    /// The theme's bars that fill from a counter (GitHub issue 461), placed
    /// by `panels` too, after the panels' lines.
    #[serde(default, rename = "bar", skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<crate::panel_lines::Bar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<crate::theme_lines::Made>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self == &Plan::default()
    }

    /// A stream's order, its entries.
    pub fn order(&self, s: Stream) -> Vec<&str> {
        let o = match s {
            Stream::Art => &self.art_order,
            Stream::MadeFrom => &self.made_from_order,
            Stream::FrameChecks => &self.frame_checks_order,
        };
        o.lines().filter(|l| !l.trim().is_empty()).collect()
    }

    fn order_mut(&mut self, s: Stream) -> &mut String {
        match s {
            Stream::Art => &mut self.art_order,
            Stream::MadeFrom => &mut self.made_from_order,
            Stream::FrameChecks => &mut self.frame_checks_order,
        }
    }

    /// Whether the plan builds the stream.
    pub fn has(&self, s: Stream) -> bool {
        !self.order(s).is_empty()
    }

    /// The exceptions: the theme's own art.txt lines that are rules (not
    /// notes), which no record makes yet.
    pub fn exceptions(&self) -> Vec<&str> {
        self.art
            .iter()
            .flat_map(|c| c.lines.split('\n'))
            .filter(|l| !is_note(l))
            .collect()
    }
}

/// A record's chunks of a stream.
pub fn held(s: Stream, art: &[Chunk], made_from: &[Chunk], frame_checks: &[Chunk]) -> Vec<Chunk> {
    match s {
        Stream::Art => art.to_vec(),
        Stream::MadeFrom => made_from.to_vec(),
        Stream::FrameChecks => frame_checks.to_vec(),
    }
}

fn slot<'a>(
    s: Stream,
    art: &'a mut Vec<Chunk>,
    made_from: &'a mut Vec<Chunk>,
    frame_checks: &'a mut Vec<Chunk>,
) -> &'a mut Vec<Chunk> {
    match s {
        Stream::Art => art,
        Stream::MadeFrom => made_from,
        Stream::FrameChecks => frame_checks,
    }
}

/// Whether a line is a note: blank, or `#` but not `#+`.
pub fn is_note(l: &str) -> bool {
    let t = l.trim_start();
    t.is_empty() || (t.starts_with('#') && !t.starts_with("#+"))
}

/// The theme's records a build reads.
pub struct Records<'a> {
    pub plan: &'a Plan,
    pub actors: &'a [Actor],
    pub rooms: &'a [Room],
    pub behaviours: &'a [Behaviour],
    /// The game's data layer the plan names, for the version 2 actors'
    /// `pic` lines (the plan's `poses NAME` entries).
    pub data: Option<&'a crate::data::Data>,
    /// The view the plan names, and the theme's per-line layers: their
    /// lines come last in art.txt, after the rooms' pieces.
    pub view: Option<&'a crate::place::View>,
    pub layers: &'a [crate::line_layer::LineLayer],
}

const THEME: &str = "theme";

impl Records<'_> {
    /// The chunks of a stream the entry's record holds; None for a record
    /// that is not there.
    fn chunks(&self, s: Stream, key: &str) -> Option<Vec<Chunk>> {
        if key == THEME {
            let p = self.plan;
            return Some(held(s, &p.art, &p.made_from, &p.frame_checks));
        }
        let (kind, name) = key.split_once(' ')?;
        match kind {
            "actor" => self
                .actors
                .iter()
                .find(|a| a.name == name)
                .map(|a| held(s, &a.art, &a.made_from, &a.frame_checks)),
            "room" => self
                .rooms
                .iter()
                .find(|r| r.name == name)
                .map(|r| held(s, &r.art, &r.made_from, &r.frame_checks)),
            _ => None,
        }
    }

    /// Every record's key, in a fixed order: the theme, the actors, the
    /// rooms.
    fn keys(&self) -> Vec<String> {
        let mut out = vec![THEME.to_owned()];
        out.extend(self.actors.iter().map(|a| format!("actor {}", a.name)));
        out.extend(self.rooms.iter().map(|r| format!("room {}", r.name)));
        out
    }

    fn figure(&self, name: &str) -> Option<(&Actor, &Figure)> {
        self.actors
            .iter()
            .find_map(|a| a.figures.iter().find(|f| f.name == name).map(|f| (a, f)))
    }

    /// A figure's lines, with the depths its actor's behaviours add.
    fn figure_lines(&self, a: &Actor, f: &Figure) -> Vec<String> {
        figure_lines(a, f, self.behaviours)
    }
}

/// Figure `f` of actor `a`'s lines, with the depths `behaviours` add.
fn figure_lines(a: &Actor, f: &Figure, behaviours: &[Behaviour]) -> Vec<String> {
    let extra = behaviour::depths_of(behaviours, &a.name, &f.name);
    actor::figure_lines_with(f, a.depth, &extra)
}

/// The figures' names in the order art.txt gives their lines: the plan's
/// `figure NAME` entries in its order, then each figure no entry names,
/// in its actor's order, as [`assemble`] places them; with no plan for
/// art.txt, [`actor::art_lines`]'s order (every part, then every anchored
/// figure).
pub fn figure_order(plan: &Plan, actors: &[Actor]) -> Vec<String> {
    let all = || actors.iter().flat_map(|a| a.figures.iter());
    if !plan.has(Stream::Art) {
        let (parts, anchored): (Vec<&Figure>, Vec<&Figure>) =
            all().partition(|f| f.anchors.is_empty());
        return parts
            .into_iter()
            .chain(anchored)
            .map(|f| f.name.clone())
            .collect();
    }
    let mut out: Vec<String> = Vec::new();
    for e in plan.order(Stream::Art) {
        if let Some(name) = e.trim().strip_prefix("figure ")
            && all().any(|f| f.name == name)
            && !out.iter().any(|n| n == name)
        {
            out.push(name.to_owned());
        }
    }
    let rest: Vec<String> = all()
        .filter(|f| !out.contains(&f.name))
        .map(|f| f.name.clone())
        .collect();
    out.extend(rest);
    out
}

/// A stream made from the records, as the plan orders it; None when the
/// plan doesn't build it. The error names each entry that can't be made.
pub fn assemble(s: Stream, r: &Records) -> Result<Option<String>, Vec<String>> {
    let order = r.plan.order(s);
    if order.is_empty() {
        return Ok(None);
    }
    let mut problems = Vec::new();
    // A version 2 room's own chunks, made from its record (GitHub issue
    // 306): the text's parts and the stage's lines of art.txt, and its
    // made-from facts.
    let mut built: BTreeMap<String, Vec<Chunk>> = BTreeMap::new();
    for x in r.rooms.iter().filter(|x| x.version() >= 2) {
        let lines: Vec<Vec<String>> = match s {
            Stream::Art => crate::room_lines::art_chunks(x).unwrap_or_else(|e| {
                problems.extend(e);
                Vec::new()
            }),
            Stream::MadeFrom => {
                let (l, bad) = crate::room_lines::made_from_lines(x, r.data);
                problems.extend(bad);
                if l.is_empty() { Vec::new() } else { vec![l] }
            }
            Stream::FrameChecks => Vec::new(),
        };
        built.insert(
            format!("room {}", x.name),
            lines
                .into_iter()
                .map(|l| Chunk {
                    lines: l.join("\n"),
                })
                .collect(),
        );
    }
    let chunks_of = |key: &str| built.get(key).cloned().or_else(|| r.chunks(s, key));
    let mut segments: Vec<Vec<String>> = Vec::new();
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    let mut last: BTreeMap<String, usize> = BTreeMap::new();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    let mut last_figure: Option<usize> = None;
    let mut placed_b: BTreeSet<&str> = BTreeSet::new();
    let mut last_behaviour: Option<usize> = None;
    let mut placed_p: BTreeSet<&str> = BTreeSet::new();
    let mut last_poses: Option<usize> = None;
    // A version 2 actor's `pic` lines, from the game's data layer, and
    // its poses' made-from facts and frame checks (GitHub issue 305).
    let poses = |a: &Actor, problems: &mut Vec<String>| -> Vec<String> {
        let Some(d) = r.data else {
            problems.push(format!(
                "actor {}: it has poses, and the theme's build plan names no data layer (`data` in [build])",
                a.name
            ));
            return Vec::new();
        };
        let one = std::slice::from_ref(a);
        let (lines, bad) = match s {
            Stream::Art => crate::data::pic_lines(one, d),
            Stream::MadeFrom => crate::data::made_from_lines(one, d),
            Stream::FrameChecks => crate::data::frame_check_lines(one, d),
        };
        problems.extend(bad);
        lines
    };
    // The theme's own lines made from its settings (GitHub issue 309).
    let mut placed_own: BTreeSet<&str> = BTreeSet::new();
    for (i, e) in order.iter().enumerate() {
        let e = e.trim();
        if [
            theme_lines::HEAD,
            theme_lines::LIMIT,
            theme_lines::SCENES,
            theme_lines::EMITTERS,
            theme_lines::FAR_LAYERS,
            PANELS,
        ]
        .contains(&e)
        {
            let p = r.plan;
            let lines = match e {
                theme_lines::HEAD => {
                    let (l, bad) = theme_lines::head_lines(s, p.head.as_ref(), p.made.as_ref());
                    problems.extend(bad);
                    Some(l)
                }
                theme_lines::LIMIT if s == Stream::Art => {
                    let mut l = p.limit.as_ref().map(theme_lines::limit_lines);
                    let more = theme_lines::routine_lines(p.lit.as_ref(), p.stands.as_ref());
                    if !more.is_empty() {
                        l.get_or_insert_with(Vec::new).extend(more);
                    }
                    l
                }
                theme_lines::SCENES if s == Stream::Art && !p.scenes.is_empty() => {
                    let (l, bad) = theme_lines::scene_lines(&p.scenes);
                    problems.extend(bad);
                    Some(l)
                }
                theme_lines::EMITTERS if s == Stream::Art && !p.emitters.is_empty() => {
                    let (l, bad) = theme_lines::emitter_lines(&p.emitters);
                    problems.extend(bad);
                    Some(l)
                }
                theme_lines::FAR_LAYERS
                    if s == Stream::Art && !(p.far_layers.is_empty() && p.skies.is_empty()) =>
                {
                    let (mut l, bad) = theme_lines::sky_lines(&p.skies, r.data);
                    problems.extend(bad);
                    let (far, bad) = theme_lines::far_layer_lines(&p.far_layers, r.data, r.view);
                    problems.extend(bad);
                    l.extend(far);
                    Some(l)
                }
                PANELS if s == Stream::Art && !(p.panels.is_empty() && p.bars.is_empty()) => {
                    let (mut l, bad) = crate::panel_lines::panel_lines(&p.panels);
                    problems.extend(bad);
                    let (bars, bad) = crate::panel_lines::bar_lines(&p.bars, &p.panels);
                    problems.extend(bad);
                    l.extend(bars);
                    Some(l)
                }
                _ => None,
            };
            if lines.is_none() {
                problems.push(format!(
                    "entry {}: the theme's [build] has nothing for `{e}` in {}",
                    i + 1,
                    s.file()
                ));
            }
            if !placed_own.insert(e) {
                problems.push(format!("entry {}: `{e}` is placed twice", i + 1));
            }
            segments.push(lines.unwrap_or_default());
            continue;
        }
        if let Some(name) = e.strip_prefix("poses ") {
            match r
                .actors
                .iter()
                .find(|a| a.name == name && a.has_pose_lines())
            {
                Some(a) => {
                    if !placed_p.insert(a.name.as_str()) {
                        problems.push(format!(
                            "entry {}: the poses of {name} are placed twice",
                            i + 1
                        ));
                    }
                    segments.push(poses(a, &mut problems));
                    last_poses = Some(i);
                }
                _ => {
                    problems.push(format!(
                        "entry {}: no actor {name} with poses or a note",
                        i + 1
                    ));
                    segments.push(Vec::new());
                }
            }
            continue;
        }
        if let Some(name) = e.strip_prefix("behaviour ") {
            match r.behaviours.iter().find(|b| b.name == name) {
                Some(b) if s == Stream::Art => {
                    if !placed_b.insert(b.name.as_str()) {
                        problems.push(format!("entry {}: behaviour {name} is placed twice", i + 1));
                    }
                    segments.push(behaviour::lines(b));
                    last_behaviour = Some(i);
                }
                _ => {
                    problems.push(format!("entry {}: no behaviour {name}", i + 1));
                    segments.push(Vec::new());
                }
            }
            continue;
        }
        if let Some(name) = e.strip_prefix("figure ") {
            match r.figure(name) {
                Some((a, f)) if s == Stream::Art => {
                    if !placed.insert(f.name.as_str()) {
                        problems.push(format!("entry {}: figure {name} is placed twice", i + 1));
                    }
                    segments.push(r.figure_lines(a, f));
                    last_figure = Some(i);
                }
                _ => {
                    problems.push(format!("entry {}: no actor has a figure {name}", i + 1));
                    segments.push(Vec::new());
                }
            }
            continue;
        }
        let Some(chunks) = chunks_of(e) else {
            problems.push(format!("entry {}: no record {e}", i + 1));
            segments.push(Vec::new());
            continue;
        };
        let n = used.entry(e.to_owned()).or_default();
        match chunks.get(*n) {
            Some(c) => segments.push(c.lines.split('\n').map(str::to_owned).collect()),
            None => {
                problems.push(format!(
                    "entry {}: {e} holds {} chunk{} of {}, and this is its {}",
                    i + 1,
                    chunks.len(),
                    if chunks.len() == 1 { "" } else { "s" },
                    s.file(),
                    *n + 1
                ));
                segments.push(Vec::new());
            }
        }
        *n += 1;
        last.insert(e.to_owned(), i);
    }
    // A record of the theme's own with no entry is named, not left out.
    let own = [
        (
            theme_lines::HEAD,
            match s {
                Stream::Art => r.plan.head.is_some(),
                Stream::MadeFrom => r.plan.made.is_some(),
                Stream::FrameChecks => false,
            },
            if s == Stream::Art {
                "[build.head]"
            } else {
                "[build.made]"
            },
        ),
        (
            theme_lines::LIMIT,
            s == Stream::Art && r.plan.limit.is_some(),
            "[build.limit]",
        ),
        (
            theme_lines::LIMIT,
            s == Stream::Art && r.plan.limit.is_none() && r.plan.lit.is_some(),
            "[build.lit]",
        ),
        (
            theme_lines::LIMIT,
            s == Stream::Art
                && r.plan.limit.is_none()
                && r.plan.lit.is_none()
                && r.plan.stands.is_some(),
            "[build.stands]",
        ),
        (
            theme_lines::SCENES,
            s == Stream::Art && !r.plan.scenes.is_empty(),
            "[[build.scene]]",
        ),
        (
            theme_lines::EMITTERS,
            s == Stream::Art && !r.plan.emitters.is_empty(),
            "[[build.emitter]]",
        ),
        (
            theme_lines::FAR_LAYERS,
            s == Stream::Art && !r.plan.far_layers.is_empty(),
            "[[build.far_layer]]",
        ),
        (
            theme_lines::FAR_LAYERS,
            s == Stream::Art && r.plan.far_layers.is_empty() && !r.plan.skies.is_empty(),
            "[[build.sky]]",
        ),
        (
            PANELS,
            s == Stream::Art && !r.plan.panels.is_empty(),
            "[[build.panel]]",
        ),
        (
            PANELS,
            s == Stream::Art && r.plan.panels.is_empty() && !r.plan.bars.is_empty(),
            "[[build.bar]]",
        ),
    ];
    for (entry, set, what) in own {
        if set && !placed_own.contains(entry) {
            problems.push(format!(
                "the theme's {what} is placed by no `{entry}` entry of {}'s order",
                s.file()
            ));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    // What the plan doesn't place yet: a record's chunks past its entries
    // after its last one, and figures after the last figure.
    let mut after: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut tail: Vec<String> = Vec::new();
    for key in r.keys() {
        let chunks = chunks_of(&key).unwrap_or_default();
        let n = used.get(&key).copied().unwrap_or(0);
        for c in chunks.iter().skip(n) {
            let lines = c.lines.split('\n').map(str::to_owned);
            match last.get(&key) {
                Some(&i) => after.entry(i).or_default().extend(lines),
                None => tail.extend(lines),
            }
        }
    }
    for a in r.actors {
        if !a.has_pose_lines() || placed_p.contains(a.name.as_str()) {
            continue;
        }
        let lines = poses(a, &mut problems);
        match last_poses {
            Some(i) => after.entry(i).or_default().extend(lines),
            None => tail.extend(lines),
        }
    }
    if s != Stream::Art && !problems.is_empty() {
        return Err(problems);
    }
    if s == Stream::Art {
        // The lines before the new format's own, whose `stage` line gives
        // the stage the pieces laid by cells and the cycles under bodies
        // need.
        let mut before: Vec<String> = Vec::new();
        for (i, seg) in segments.iter().enumerate() {
            before.extend(seg.iter().cloned());
            before.extend(after.get(&i).into_iter().flatten().cloned());
        }
        // The cycles drawn under the actors' bodies (GitHub issue 306),
        // after every entry's lines, so after the `stage` line.
        if r.actors.iter().any(|a| !a.under.is_empty()) {
            match r.data {
                Some(d) => {
                    let (lines, bad) = crate::data::under_lines(r.actors, d);
                    if !lines.is_empty()
                        && !before.iter().chain(&tail).any(|l| l.starts_with("stage "))
                    {
                        problems.push(
                            "an actor's `[[under]]` draws the stage's pictures, and art.txt has no `stage` line before it"
                                .to_owned(),
                        );
                    }
                    tail.extend(lines);
                    problems.extend(bad);
                }
                None => problems.push(
                    "an actor has an `[[under]]`, and the theme's build plan names no data layer (`data` in [build])"
                        .to_owned(),
                ),
            }
        }
        // The new format's own lines, last: the view, each room's
        // pieces, the per-line layers.
        let has_pieces = r.rooms.iter().any(|x| !x.pieces.is_empty());
        if let Some(v) = r.view {
            tail.extend(crate::data::view_lines(v));
            let placing = v.placing().is_some();
            if let Some(d) = r.data {
                let (lines, bad) = crate::data::place_lines(r.actors, d, placing);
                tail.extend(lines);
                problems.extend(bad);
            }
            problems.extend(camera_problems(r, v));
            problems.extend(radial_problems(r, v));
            // A view that places draws none of the board's layout, so no
            // piece laid on its cells (GitHub issue 310).
            if placing {
                for x in r.rooms {
                    for p in x.pieces.iter().filter(|p| p.by_cells()) {
                        problems.push(format!(
                            "room {}: piece {} is laid by cells of the board's screen, and the view {} places what it draws: give the piece a size and a place (`size`, `at`, `lane`, `distance`)",
                            x.name, p.name, v.name
                        ));
                    }
                }
            }
            // A room not yet in pieces keeps its cut rules (GitHub issue
            // 305).
            if has_pieces || placing {
                tail.extend(crate::room_lines::view_cuts(r.rooms));
            }
        } else if has_pieces || !r.layers.is_empty() {
            problems.push(
                "the theme has pieces or per-line layers, and its build plan names no view (`view` in [build])"
                    .to_owned(),
            );
        }
        if has_pieces {
            // A piece whose fields don't go together is named, not drawn
            // as something else (GitHub issue 305).
            for x in r.rooms.iter().filter(|x| !x.pieces.is_empty()) {
                problems.extend(
                    x.problems()
                        .into_iter()
                        .map(|e| format!("room {}: {e}", x.name)),
                );
            }
            match r.data {
                Some(d) => {
                    let (lines, bad) = crate::data::piece_lines(r.rooms, d);
                    tail.extend(lines);
                    problems.extend(bad);
                    // The pieces laid by cells: after every line before
                    // them, whose `stage` line gives their scale.
                    let mut before = before.clone();
                    before.extend(tail.iter().cloned());
                    let (lines, bad) = crate::room_lines::cell_lines(r.rooms, d, &before);
                    tail.extend(lines);
                    problems.extend(bad);
                }
                None => problems.push(
                    "the theme's rooms have pieces, and its build plan names no data layer (`data` in [build])"
                        .to_owned(),
                ),
            }
        }
        // A plane's lines are made by a camera (GitHub issue 329).
        if let Some(v) = r.view {
            for (l, p) in r
                .layers
                .iter()
                .filter_map(|l| l.plane.as_ref().map(|p| (l, p)))
            {
                match v.placing() {
                    Some(gp_present::place::Placing::Perspective(c)) if c.height != p.height => {}
                    Some(gp_present::place::Placing::Camera(_)) if p.turn.is_none() => {}
                    Some(gp_present::place::Placing::Camera(_)) => problems.push(format!(
                        "line layer {}: its plane has a `turn`, and the camera of the view {} turns what it sees itself: take the `turn` out",
                        l.name, v.name
                    )),
                    Some(gp_present::place::Placing::Perspective(_)) => problems.push(format!(
                        "line layer {}: its plane is as high as the camera of the view {}, which sees it edge on",
                        l.name, v.name
                    )),
                    _ => problems.push(format!(
                        "line layer {}: a plane needs a view of the kind perspective or camera, and the view {} is {}",
                        l.name, v.name, v.kind
                    )),
                }
            }
        }
        let (lines, bad) = crate::data::layer_lines(r.layers, r.data);
        tail.extend(lines);
        problems.extend(bad);
        if !problems.is_empty() {
            return Err(problems);
        }
        for a in r.actors {
            for f in &a.figures {
                if placed.contains(f.name.as_str()) {
                    continue;
                }
                let lines = r.figure_lines(a, f);
                match last_figure {
                    Some(i) => after.entry(i).or_default().extend(lines),
                    None => tail.extend(lines),
                }
            }
        }
        for b in r.behaviours {
            if placed_b.contains(b.name.as_str()) || !behaviour::has_lines(b) {
                continue;
            }
            match last_behaviour.or(last_figure) {
                Some(i) => after.entry(i).or_default().extend(behaviour::lines(b)),
                None => tail.extend(behaviour::lines(b)),
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for (i, seg) in segments.into_iter().enumerate() {
        out.extend(seg);
        if let Some(more) = after.remove(&i) {
            out.extend(more);
        }
    }
    out.extend(tail);
    let mut text = out.join("\n");
    text.push('\n');
    Ok(Some(text))
}

/// What the theme's records ask of a camera that its view `v` hasn't one
/// for: a place so far across, and a picture by the angle it is seen from
/// (GitHub issues 326 and 351), which a radial view's lanes give too (342).
fn camera_problems(r: &Records, v: &crate::place::View) -> Vec<String> {
    use gp_present::place::Placing;
    let placing = v.placing();
    if placing.as_ref().is_some_and(Placing::takes_across) {
        return Vec::new();
    }
    let sides = placing.as_ref().is_some_and(Placing::sees_sides);
    let across = |p: &Option<crate::place::Place>| p.as_ref().is_some_and(|p| p.across.is_some());
    let mut out = Vec::new();
    let mut say = |what: String, kinds: &str| {
        out.push(format!(
            "{what}, for a view of the kind {kinds}, and the view {} is {}",
            v.name, v.kind
        ));
    };
    const CAMERAS: &str = "perspective or camera";
    for a in r.actors {
        if across(&a.place) {
            say(
                format!("actor {}: its place has an `across`", a.name),
                CAMERAS,
            );
        }
        if let Some(p) = a.poses.iter().find(|p| !sides && !p.angles.is_empty()) {
            say(
                format!("actor {}: pose {} has an `[[angle]]`", a.name, p.name),
                "perspective, camera or radial",
            );
        }
    }
    for b in r.data.iter().flat_map(|d| &d.bodies) {
        if across(&b.place) {
            say(
                format!("body {}: its place has an `across`", b.name),
                CAMERAS,
            );
        }
    }
    out
}

/// What the theme's records ask of a radial view (GitHub issue 342) that its
/// view `v` is not: to turn a draw with its lane, and to cut a piece where it
/// stands on a line. And a piece whose fields for one don't go together.
fn radial_problems(r: &Records, v: &crate::place::View) -> Vec<String> {
    let mut out = Vec::new();
    let turned = |p: &Option<crate::place::Place>| p.as_ref().is_some_and(|p| p.turned);
    let mut asks = Vec::new();
    for a in r.actors.iter().filter(|a| turned(&a.place)) {
        asks.push(format!("actor {}: its place is `turned`", a.name));
    }
    for b in r.data.iter().flat_map(|d| &d.bodies) {
        if turned(&b.place) {
            asks.push(format!("body {}: its place is `turned`", b.name));
        }
    }
    for x in r.rooms {
        for p in &x.pieces {
            let what = format!("room {}: piece {}", x.name, p.name);
            if p.turned {
                asks.push(format!("{what} is `turned`"));
            }
            if p.base.is_some() {
                asks.push(format!("{what} has a `base`"));
            }
            if (p.turned || p.base.is_some()) && (p.lane.is_none() || p.by_cells()) {
                out.push(format!(
                    "{what}: `turned` and `base` are for a piece placed on a `lane`"
                ));
            }
            if p.tall < 0 || p.tall != 0 && p.base.is_none() {
                out.push(format!(
                    "{what}: `tall` goes with a `base`, and is 0 or more"
                ));
            }
        }
    }
    if v.kind != crate::place::RADIAL {
        out.extend(asks.into_iter().map(|a| {
            format!(
                "{a}, for a view of the kind radial, and the view {} is {}",
                v.name, v.kind
            )
        }));
    }
    out
}

/// Who a line of a built file is: a figure's (made), an actor's, a
/// room's or the theme's own.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Owner {
    Figure(String),
    Behaviour(String),
    Actor(String),
    Room(String),
    Theme,
}

impl Owner {
    /// The owner a record's key names (not the theme's).
    fn of_key(k: &str) -> Option<Owner> {
        match k.split_once(' ')? {
            ("actor", n) => Some(Owner::Actor(n.to_owned())),
            ("room", n) => Some(Owner::Room(n.to_owned())),
            _ => None,
        }
    }

    fn key(&self) -> String {
        match self {
            Owner::Figure(n) => format!("figure {n}"),
            Owner::Behaviour(n) => format!("behaviour {n}"),
            Owner::Actor(n) => format!("actor {n}"),
            Owner::Room(n) => format!("room {n}"),
            Owner::Theme => THEME.to_owned(),
        }
    }
}

/// The board's sprite code (and bank) of a kit sprite's name:
/// `sprite-customer-1f@0` is `1f@0`.
fn code_of(n: &str) -> Option<&str> {
    n.strip_prefix("sprite-")?.rsplit_once('-').map(|(_, c)| c)
}

/// Whose a sprite or picture name is.
struct Who<'a> {
    exact: BTreeMap<&'a str, &'a str>,
    base: BTreeMap<&'a str, &'a str>,
    figure: BTreeMap<&'a str, &'a str>,
    /// Each behaviour's actor, by the behaviour's name.
    behaviour: BTreeMap<&'a str, &'a str>,
    /// Each line a behaviour makes, by its text: the behaviour's name.
    behaviour_line: BTreeMap<String, &'a str>,
    /// By the board's sprite code and bank (`1f@0`, and `1f`), the last
    /// part of a kit name: another entity's sprite of the same code draws
    /// the same picture of the board's.
    code: BTreeMap<&'a str, &'a str>,
    rooms: BTreeSet<String>,
    /// Whose a name is by the lines of art.txt that draw it (a cut's
    /// [`Cut::named`]).
    hints: &'a BTreeMap<String, String>,
    /// Each rule line an actor's art chunks hold now, by its text: the
    /// actor, or None for a line two actors hold.
    held: BTreeMap<&'a str, Option<&'a str>>,
}

impl<'a> Who<'a> {
    /// From the actors with their sprites made whole (actor::resolve) and
    /// the rooms' names.
    fn of(
        actors: &'a [Actor],
        behaviours: &'a [Behaviour],
        rooms: BTreeSet<String>,
        hints: &'a BTreeMap<String, String>,
    ) -> Self {
        let mut w = Who {
            exact: BTreeMap::new(),
            base: BTreeMap::new(),
            figure: BTreeMap::new(),
            behaviour: BTreeMap::new(),
            behaviour_line: BTreeMap::new(),
            code: BTreeMap::new(),
            rooms,
            hints,
            held: BTreeMap::new(),
        };
        for a in actors {
            for l in a.art.iter().flat_map(|c| c.lines.split('\n')) {
                if is_note(l) {
                    continue;
                }
                w.held
                    .entry(l)
                    .and_modify(|h| {
                        if *h != Some(a.name.as_str()) {
                            *h = None;
                        }
                    })
                    .or_insert(Some(a.name.as_str()));
            }
        }
        for a in actors {
            for s in a.sprites.iter().chain(&a.shares) {
                w.exact.entry(s.as_str()).or_insert(a.name.as_str());
                w.base.entry(actor::bank_of(s).0).or_insert(a.name.as_str());
                if let Some(c) = code_of(s) {
                    w.code.entry(c).or_insert(a.name.as_str());
                    w.code.entry(actor::bank_of(c).0).or_insert(a.name.as_str());
                }
            }
            for f in &a.figures {
                w.figure.insert(f.name.as_str(), a.name.as_str());
                w.exact.entry(f.name.as_str()).or_insert(a.name.as_str());
            }
        }
        for b in behaviours {
            w.behaviour.insert(b.name.as_str(), b.actor.as_str());
            for l in behaviour::lines(b) {
                w.behaviour_line.entry(l).or_insert(b.name.as_str());
            }
        }
        w
    }

    /// The owner of a name, when it has one.
    fn name(&self, n: &str) -> Option<Owner> {
        if n.starts_with("letter-") || n.starts_with("counter-") {
            return Some(Owner::Room(room::TEXT.to_owned()));
        }
        if let Some(a) = self
            .exact
            .get(n)
            .or_else(|| self.base.get(actor::bank_of(n).0))
        {
            return Some(Owner::Actor((*a).to_owned()));
        }
        let bare = n.split('@').next().unwrap_or(n);
        if self.rooms.contains(bare) {
            return Some(Owner::Room(bare.to_owned()));
        }
        self.hints
            .get(n)
            .and_then(|k| Owner::of_key(k))
            .or_else(|| {
                let a = self.code.get(code_of(n)?)?;
                Some(Owner::Actor((*a).to_owned()))
            })
    }

    /// The owner of the first of `words` that has one.
    fn first(&self, words: &[&str]) -> Option<Owner> {
        words.iter().find_map(|w| self.name(w))
    }
}

/// The picture files a rule line draws.
fn files_of(l: &str) -> impl Iterator<Item = &str> {
    l.split_whitespace()
        .map(|x| x.split_once('=').map_or(x, |(_, v)| v))
        .filter(|x| gp_theme::pix::names_picture(x))
}

/// The owner of each rule line of art.txt (None for a note), and the name
/// each line is about (the sprite or picture it draws).
fn art_owners<'t>(lines: &[&'t str], who: &Who) -> (Vec<Option<Owner>>, Vec<Option<&'t str>>) {
    let mut room: Option<String> = None;
    let mut out = Vec::with_capacity(lines.len());
    let mut about = Vec::with_capacity(lines.len());
    for l in lines {
        if is_note(l) {
            out.push(None);
            about.push(None);
            continue;
        }
        if let Some(b) = who.behaviour_line.get(*l) {
            out.push(Some(Owner::Behaviour((*b).to_owned())));
            about.push(None);
            continue;
        }
        let w: Vec<&'t str> = l.split_whitespace().collect();
        let hash = w[0] == "#+";
        let kind = if hash {
            w.get(1).copied().unwrap_or("")
        } else {
            w[0]
        };
        let rest: &[&'t str] = if hash {
            w.get(2..).unwrap_or(&[])
        } else {
            &w[1..]
        };
        // What a `with`, `on` or `when` rule draws: the name after its
        // `pic` or `also`.
        let drawn = w
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, x)| **x == "pic" || **x == "also")
            .and_then(|(i, _)| w.get(i + 1).copied());
        about.push(drawn.or_else(|| rest.first().copied()));
        let roomish =
            kind.starts_with("room_") || kind == "stage_piece" || (kind == "on" && drawn.is_none());
        let owner = if hash && kind == "room" {
            room = rest.first().map(|n| (*n).to_owned());
            room.clone().map_or(Owner::Theme, Owner::Room)
        } else if let (true, Some(r)) = (roomish, room.as_ref()) {
            Owner::Room(r.clone())
        } else {
            room = None;
            if kind == "stage" || kind == "stage_piece" {
                Owner::Room(room::STAGE.to_owned())
            } else if hash && kind.starts_with("sprite") {
                let fig = rest
                    .first()
                    .map(|n| n.split('/').next().unwrap_or(n))
                    .unwrap_or("");
                if who.figure.contains_key(fig) {
                    Owner::Figure(fig.to_owned())
                } else {
                    Owner::Theme
                }
            } else if hash && (kind.starts_with("text_") || kind.starts_with("counter_")) {
                Owner::Room(room::TEXT.to_owned())
            } else if kind.starts_with("room") || kind == "gp-art" {
                Owner::Theme
            } else {
                let mut words: Vec<&str> = drawn.into_iter().collect();
                words.extend(rest.iter().copied());
                who.first(&words).unwrap_or(Owner::Theme)
            }
        };
        out.push(Some(owner));
    }
    // A line of a sprite no actor names is the record's whose lines draw
    // the same picture file, or the same sprite: the attract scene's guest
    // drawn with his own pictures is his actor's.
    let mut by_file: BTreeMap<&str, Owner> = BTreeMap::new();
    let mut by_name: BTreeMap<&str, Owner> = BTreeMap::new();
    for (i, o) in out.iter().enumerate() {
        if let Some(o @ (Owner::Actor(_) | Owner::Room(_))) = o {
            for f in files_of(lines[i]) {
                by_file.entry(f).or_insert_with(|| o.clone());
            }
            if let (Owner::Actor(_), Some(n)) = (o, about[i]) {
                by_name.entry(n).or_insert_with(|| o.clone());
            }
        }
    }
    for i in 0..out.len() {
        if out[i] != Some(Owner::Theme) {
            continue;
        }
        let found = about[i]
            .filter(|n| n.contains('-'))
            .and_then(|n| by_name.get(n))
            .or_else(|| files_of(lines[i]).find_map(|f| by_file.get(f)));
        if let Some(o) = found {
            out[i] = Some(o.clone());
        }
    }
    // A line an actor's record holds stays in it (GitHub issue 276): a
    // `#+ recolor` line names the board's sprite with no bank, which no
    // record may list, and went to the theme's own lines, or to the first
    // actor of another bank.
    for (i, o) in out.iter_mut().enumerate() {
        if let Some(o @ (Owner::Theme | Owner::Actor(_))) = o
            && let Some(Some(h)) = who.held.get(lines[i])
        {
            *o = Owner::Actor((*h).to_owned());
        }
    }
    (out, about)
}

/// The owner of each rule line of a side file; None for a note.
fn side_owners(s: Stream, lines: &[&str], who: &Who) -> Vec<Option<Owner>> {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if is_note(l) {
                return None;
            }
            let w: Vec<&str> = l.split_whitespace().collect();
            if i == 0 || matches!(w[0], "sheets" | "made-with") {
                return Some(Owner::Theme);
            }
            let words: &[&str] = match s {
                // PICTURE CELL SHA256 ...
                Stream::FrameChecks => &w[..1],
                _ => &w[1..],
            };
            Some(who.first(words).unwrap_or(Owner::Theme))
        })
        .collect()
}

/// A built file read into its records' chunks and the order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cut {
    /// One entry a chunk or figure.
    pub order: Vec<String>,
    /// Each record's chunks, by its key (`theme`, `actor NAME`, `room
    /// NAME`).
    pub held: BTreeMap<String, Vec<Chunk>>,
    /// Of art.txt: whose each sprite or picture a line draws is, by the
    /// record that holds the line; a side file's cut finds the owner of a
    /// name no actor lists by it.
    pub named: BTreeMap<String, String>,
}

/// Reads a built file's text into its records: `actors` with their
/// sprites made whole (actor::resolve), `rooms` the names of the theme's
/// rooms (those art.txt opens are found in it too), `named` art.txt's cut's
/// [`Cut::named`] for a side file. The error names a figure whose lines in
/// the file are not the ones its actor makes, or not together.
pub fn cut(
    s: Stream,
    text: &str,
    actors: &[Actor],
    behaviours: &[Behaviour],
    rooms: BTreeSet<String>,
    named: &BTreeMap<String, String>,
) -> Result<Cut, String> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    if body.is_empty() {
        return Ok(Cut::default());
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let who = Who::of(actors, behaviours, rooms, named);
    let mut c = Cut::default();
    let rule = match s {
        Stream::Art => {
            let (owners, about) = art_owners(&lines, &who);
            for (o, n) in owners.iter().zip(&about) {
                if let (Some(o @ (Owner::Actor(_) | Owner::Room(_))), Some(n)) = (o, n) {
                    c.named.entry((*n).to_owned()).or_insert_with(|| o.key());
                }
            }
            owners
        }
        _ => side_owners(s, &lines, &who),
    };
    // A note is the record's whose line follows it (a figure's and a
    // behaviour's notes are its actor's); the notes at the end are the
    // last line's.
    let held_by = |o: &Owner| match o {
        Owner::Figure(f) => {
            Owner::Actor(who.figure.get(f.as_str()).copied().unwrap_or("").to_owned())
        }
        Owner::Behaviour(b) => Owner::Actor(
            who.behaviour
                .get(b.as_str())
                .copied()
                .unwrap_or("")
                .to_owned(),
        ),
        o => o.clone(),
    };
    let mut owners: Vec<Owner> = vec![Owner::Theme; lines.len()];
    let mut next: Option<Owner> = None;
    for i in (0..lines.len()).rev() {
        if let Some(o) = &rule[i] {
            owners[i] = o.clone();
            next = Some(held_by(o));
        } else {
            owners[i] = next.clone().unwrap_or_else(|| {
                rule[..i]
                    .iter()
                    .rev()
                    .flatten()
                    .next()
                    .map_or(Owner::Theme, held_by)
            });
        }
    }
    // The runs of lines of one owner.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && owners[j] == owners[i] {
            j += 1;
        }
        runs.push((i, j));
        i = j;
    }
    let mut seen_figures = BTreeSet::new();
    for &(i, _) in &runs {
        if let o @ (Owner::Figure(_) | Owner::Behaviour(_)) = &owners[i]
            && !seen_figures.insert(o.key())
        {
            return Err(format!(
                "{}: its lines are in two places of {} (again at line {}); they are made together",
                o.key(),
                s.file(),
                i + 1
            ));
        }
    }
    for (i, j) in runs {
        let o = &owners[i];
        let key = o.key();
        if let Owner::Figure(name) = o {
            let Some((a, f)) = actors
                .iter()
                .find_map(|a| a.figures.iter().find(|f| &f.name == name).map(|f| (a, f)))
            else {
                return Err(format!("figure {name}: no actor has it"));
            };
            let made = figure_lines(a, f, behaviours);
            let have: Vec<String> = lines[i..j].iter().map(|l| (*l).to_owned()).collect();
            if made != have {
                let at = made
                    .iter()
                    .zip(&have)
                    .position(|(m, h)| m != h)
                    .unwrap_or_else(|| made.len().min(have.len()));
                return Err(format!(
                    "figure {name}: line {} of {} is {:?}, its actor {} makes {:?}",
                    i + at + 1,
                    s.file(),
                    have.get(at).map_or("", String::as_str),
                    a.name,
                    made.get(at).map_or("", String::as_str)
                ));
            }
        } else if let Owner::Behaviour(name) = o {
            let b = behaviours
                .iter()
                .find(|b| &b.name == name)
                .ok_or_else(|| format!("behaviour {name}: not there"))?;
            let made = behaviour::lines(b);
            let have: Vec<String> = lines[i..j].iter().map(|l| (*l).to_owned()).collect();
            if made != have {
                return Err(format!(
                    "behaviour {name}: its lines at line {} of {} are not the {} it makes, in its order",
                    i + 1,
                    s.file(),
                    made.len()
                ));
            }
        } else {
            c.held.entry(key.clone()).or_default().push(Chunk {
                lines: lines[i..j].join("\n"),
            });
        }
        c.order.push(key);
    }
    Ok(c)
}

/// The rooms a cut of art.txt names that `have` (the theme's rooms by
/// name) does not.
pub fn new_rooms(c: &Cut, have: &BTreeSet<String>) -> Vec<String> {
    c.held
        .keys()
        .filter_map(|k| k.strip_prefix("room "))
        .filter(|n| !have.contains(*n))
        .map(str::to_owned)
        .collect()
}

/// Puts the cuts on the records: each stream cut replaces every record's
/// chunks of it and its order; a room a cut names and `rooms` lacks is
/// made. Streams not cut are left as they are.
pub fn apply(cuts: &[(Stream, Cut)], plan: &mut Plan, actors: &mut [Actor], rooms: &mut Vec<Room>) {
    for (s, c) in cuts {
        let s = *s;
        for n in c.held.keys().filter_map(|k| k.strip_prefix("room ")) {
            if !rooms.iter().any(|r| r.name == n) {
                rooms.push(Room {
                    name: n.to_owned(),
                    ..Room::default()
                });
            }
        }
        let take = |key: &str| c.held.get(key).cloned().unwrap_or_default();
        *slot(
            s,
            &mut plan.art,
            &mut plan.made_from,
            &mut plan.frame_checks,
        ) = take(THEME);
        for a in actors.iter_mut() {
            *slot(s, &mut a.art, &mut a.made_from, &mut a.frame_checks) =
                take(&format!("actor {}", a.name));
        }
        for r in rooms.iter_mut() {
            *slot(s, &mut r.art, &mut r.made_from, &mut r.frame_checks) =
                take(&format!("room {}", r.name));
        }
        let mut o = c.order.join("\n");
        if !o.is_empty() {
            o.push('\n');
        }
        *plan.order_mut(s) = o;
    }
    rooms.sort_by(|a, b| a.name.cmp(&b.name));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Figure;

    /// GitHub issue 296: a version 2 actor's `pic` lines are made from
    /// the game's data layer, where the plan's `poses NAME` entry puts
    /// them, or last; with no data layer the build names the actor.
    #[test]
    fn a_version_2_actor_s_pic_lines_come_from_the_data_layer() {
        let hopper = crate::actor::from_text(
            "format = \"gp-actor 2\"\nname = \"hopper\"\nbody = \"player\"\n\n\
             [[pose]]\nname = \"stand\"\nart = \"art/hopper.png\"\nsize = [16, 16]\n",
        )
        .unwrap();
        let data = crate::data::from_text(
            "set = \"first\"\n[[body]]\nname = \"player\"\n[[body.pose]]\nname = \"stand\"\n\
             builds = [\"frame-1-0.png\"]\n",
        )
        .unwrap();
        let mut plan = Plan {
            art_order: "theme\nposes hopper\ntheme\n".into(),
            art: vec![
                Chunk {
                    lines: "scale 4".into(),
                },
                Chunk {
                    lines: "# the end".into(),
                },
            ],
            data: "first".into(),
            ..Plan::default()
        };
        let actors = [hopper];
        let made = |plan: &Plan, data: Option<&crate::data::Data>| {
            assemble(
                Stream::Art,
                &Records {
                    plan,
                    actors: &actors,
                    rooms: &[],
                    behaviours: &[],
                    data,
                    view: None,
                    layers: &[],
                },
            )
        };
        assert_eq!(
            made(&plan, Some(&data)).unwrap().unwrap(),
            "scale 4\npic frame-1-0.png art/hopper.png 16 16 0 0\n# the end\n"
        );
        let e = made(&plan, None).unwrap_err();
        assert!(e[0].contains("names no data layer"), "{e:?}");
        // With no entry of its own, the lines come last.
        plan.art_order = "theme\ntheme\n".into();
        assert_eq!(
            made(&plan, Some(&data)).unwrap().unwrap(),
            "scale 4\n# the end\npic frame-1-0.png art/hopper.png 16 16 0 0\n"
        );
    }

    /// GitHub issues 326 and 351: a body so far across a camera's world, its
    /// picture for each side and a plane are lines a painter reads, and what
    /// a view has no camera for is named.
    #[test]
    fn a_camera_s_view_builds_places_across_and_pictures_by_angle() {
        let post = "format = \"gp-actor 2\"\nname = \"post\"\nbody = \"post\"\n\n[place]\n\
            across = \"x\"\ndistance = \"y\"\nheight = { counter = \"high\" }\n\
            faces = { by = \"way\", circle = 256 }\n\n[[pose]]\nname = \"stand\"\n\
            art = \"art/front.png\"\nsize = [24, 48]\nat = [-8, -32]\n\n[[pose.angle]]\n\
            degrees = 270\nart = \"art/side.png\"\nsize = [24, 48]\nat = [-8, -32]\nflip = true\n";
        let data = crate::data::from_text(
            "set = \"first\"\n[[body]]\nname = \"post\"\n[[body.pose]]\nname = \"stand\"\n\
             builds = [\"frame-1-0.png\"]\n",
        )
        .unwrap();
        let ground = "format = \"gp-line-layer 2\"\nname = \"field\"\nart = \"art/field.png\"\n\n\
            [plane]\nsize = [64, 64]\nalong = 64\nacross = 64\n";
        let flight = "name = \"flight\"\nkind = \"camera\"\nvanish = [128, 96]\nfocal = 160\n\
            [camera]\nacross = \"x\"\nheight = 40\n";
        let tilt = "format = \"gp-view 2\"\nname = \"tilt\"\nkind = \"oblique\"\norigin = [0, 0]\n\
            along = [1024, 0]\nacross = [0, -1024]\nlanes = [0]\n";
        let plan = Plan {
            art_order: "theme\nposes post\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1\nscale 4".into(),
            }],
            data: "first".into(),
            ..Plan::default()
        };
        let made = |actor: &str, view: &str, layer: &str| {
            assemble(
                Stream::Art,
                &Records {
                    plan: &plan,
                    actors: &[crate::actor::from_text(actor).unwrap()],
                    rooms: &[],
                    behaviours: &[],
                    data: Some(&data),
                    view: Some(&crate::place::from_text(view).unwrap()),
                    layers: &[crate::line_layer::from_text(layer).unwrap()],
                },
            )
        };
        let text = made(post, flight, ground).unwrap().unwrap();
        for line in [
            "#+ view camera 128 96 160 360 field:x 0 40 0 0 0",
            "#+ place frame-1-0.png across:x y counter:high",
            "#+ faces frame-1-0.png field:way 256",
            "#+ angle frame-1-0.png 270 art/side.png 24 48 -8 -32 flip",
            "#+ plane - field art/field.png 64 64 0 64 64",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        let rules = gp_present::art::ArtRules::read(&text).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        // The camera turns the plane itself.
        let turned = ground.replace("layer 2", "layer 3") + "[plane.turn]\nby = 4\ncircle = 8\n";
        let e = made(post, flight, &turned).unwrap_err();
        assert!(
            e.len() == 1 && e[0].contains("take the `turn` out"),
            "{e:?}"
        );
        // One side of everything is all an oblique view sees.
        let e = made(post, tilt, ground).unwrap_err().join("\n");
        for want in [
            "has an `across`",
            "pose stand has an `[[angle]]`",
            "a plane needs a view",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        for (from, to, want) in [
            ("degrees = 270", "degrees = 360", "0 to 359 degrees"),
            ("circle = 256", "circle = 0", "a `circle` of 1 or more"),
        ] {
            let e = made(&post.replace(from, to), flight, ground).unwrap_err();
            assert!(e.iter().any(|e| e.contains(want)), "{want}: {e:?}");
        }
    }

    /// GitHub issue 342: a radial view turns a body and a piece with their
    /// lane, cuts a piece along the line it stands on and shows a body's
    /// picture for its lane; what another view hasn't got is named.
    #[test]
    fn a_radial_view_s_turned_draws_and_long_pieces_are_named_by_record() {
        let walker = "format = \"gp-actor 2\"\nname = \"walker\"\nbody = \"walker\"\n\n[place]\n\
            lane = 0\ndistance = \"x\"\nturned = true\n\n[[pose]]\nname = \"walk\"\n\
            art = \"art/walk.png\"\nsize = [12, 20]\n\n[[pose.angle]]\ndegrees = 60\n\
            art = \"art/walk-60.png\"\nsize = [12, 20]\n";
        let hall = "format = \"gp-room 2\"\nname = \"hall\"\n\n[[piece]]\nname = \"bar\"\n\
            art = \"art/bar.png\"\nsize = [8, 40]\nat = [9, 0]\nlane = 1\ndistance = 18\n\
            turned = true\nbase = [[4, 0], [4, 40]]\ntall = 3\n";
        let data = crate::data::from_text(
            "set = \"first\"\n[[body]]\nname = \"walker\"\n[[body.pose]]\nname = \"walk\"\n\
             builds = [\"frame-0-0.png\"]\n[[room]]\nname = \"hall\"\nscreen = \"level-main.png\"\n",
        )
        .unwrap();
        let radial = "format = \"gp-view 4\"\nname = \"station\"\nkind = \"radial\"\n\
            origin = [128, 120]\n[[ray]]\nlane = 0\nangle = 0\n[[ray]]\nlane = 1\nangle = 60\n";
        let tilt = "format = \"gp-view 2\"\nname = \"tilt\"\nkind = \"oblique\"\norigin = [0, 0]\n\
            along = [1024, 0]\nacross = [0, -1024]\nlanes = [1, 0]\n";
        let plan = Plan {
            art_order: "theme\nposes walker\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1\nscale 4".into(),
            }],
            data: "first".into(),
            ..Plan::default()
        };
        let made = |room: &str, view: &str| {
            assemble(
                Stream::Art,
                &Records {
                    plan: &plan,
                    actors: &[crate::actor::from_text(walker).unwrap()],
                    rooms: &[crate::room::from_text(room).unwrap()],
                    behaviours: &[],
                    data: Some(&data),
                    view: Some(&crate::place::from_text(view).unwrap()),
                    layers: &[],
                },
            )
        };
        let text = made(hall, radial).unwrap().unwrap();
        for line in [
            "#+ view radial 128 120 0 1024 1024 0 -1024 360",
            "#+ ray 1 60",
            "#+ turned frame-0-0.png",
            "#+ angle frame-0-0.png 60 art/walk-60.png 12 20 0 0",
            "#+ piece_turned level-main.png bar",
            "#+ piece_base level-main.png bar 4 0 4 40 3",
        ] {
            assert_eq!(
                text.lines().filter(|l| *l == line).count(),
                1,
                "{line}\n{text}"
            );
        }
        let rules = gp_present::art::ArtRules::read(&text).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        let e = made(hall, tilt).unwrap_err().join("\n");
        for want in [
            "pose walk has an `[[angle]]`, for a view of the kind perspective, camera or radial",
            "its place is `turned`, for a view of the kind radial",
            "piece bar is `turned`",
            "piece bar has a `base`",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        for (from, to, want) in [
            ("lane = 1\n", "", "placed on a `lane`"),
            (
                "base = [[4, 0], [4, 40]]\n",
                "",
                "`tall` goes with a `base`",
            ),
            ("tall = 3", "tall = -3", "0 or more"),
        ] {
            let e = made(&hall.replace(from, to), radial).unwrap_err();
            assert!(e.iter().any(|e| e.contains(want)), "{want}: {e:?}");
        }
    }

    /// GitHub issue 309: the theme's own lines are made from its settings
    /// where the plan's `head`, `limit` and `scenes` entries put them, and
    /// a record with no entry is named.
    #[test]
    fn the_theme_s_own_lines_are_made_from_its_settings() {
        let settings: crate::theme::Settings = toml::from_str(
            r#"[build]
art_order = "head\nlimit\nscenes\nemitters\nfar_layers\n"
made_from_order = "head\n"
frame_checks_order = "head\n"

[build.head]
note = "Moss Hop in clay."
scale = 8
draw_scale = 4

[build.limit]
on = false

[build.lit]
white = 80
halo = 20
cover = 40

[build.stands]
tall = 360

[[build.scene]]
name = "credits"
file = "scenes/credits.txt"

[[build.scene.when]]
then = [{ counter = "pond", cmp = "==", value = 3 }]

[[build.emitter]]
name = "puff"
color = "ffcc00"
count = 8
life = [10, 20]

[[build.far_layer]]
name = "hills"
art = "art/hills.png"
size = [64, 48]
rate = [512, 1024]

[[build.sky]]
boxes = [[0, 0, 512, 160]]

[build.made]
sheets = "sheets.json"
made_with = ["Runway"]
"#,
        )
        .unwrap();
        let mut plan = settings.build;
        let made = |s: Stream, plan: &Plan| {
            assemble(
                s,
                &Records {
                    plan,
                    actors: &[],
                    rooms: &[],
                    behaviours: &[],
                    data: None,
                    view: None,
                    layers: &[],
                },
            )
        };
        assert_eq!(
            made(Stream::Art, &plan).unwrap().unwrap(),
            "gp-art 1\n# Moss Hop in clay.\nscale 8\n#+ draw_scale 4\nlimit off\n\
             #+ lit 80 20 40\n#+ stands 360\n\
             #+ scene credits scenes/credits.txt\n#+ scene_when credits pond == 3\n\
             #+ emitter puff 8 10 20 0 0 0 360 0 0 0 1 1 color=ffcc00\n\
             #+ sky - 0 0 512 160\n\
             #+ far_layer - hills art/hills.png 64 48 0 0 512 1024 none behind\n"
        );
        assert_eq!(
            made(Stream::MadeFrom, &plan).unwrap().unwrap(),
            "gp-made-from 1\nsheets sheets.json\nmade-with Runway\n"
        );
        assert_eq!(
            made(Stream::FrameChecks, &plan).unwrap().unwrap(),
            "gp-frame-checks 1\n"
        );
        // The settings are written and read back the same.
        let text = toml::to_string(&crate::theme::Settings {
            build: plan.clone(),
            ..Default::default()
        })
        .unwrap();
        let back: crate::theme::Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.build, plan);
        // A record no entry places, and an entry with no record.
        plan.art_order = "head\nscenes\n".into();
        let e = made(Stream::Art, &plan).unwrap_err();
        assert!(
            e[0].contains("[build.limit] is placed by no `limit` entry"),
            "{e:?}"
        );
        assert!(e[1].contains("[[build.emitter]] is placed by no"), "{e:?}");
        assert!(
            e[2].contains("[[build.far_layer]] is placed by no `far_layers` entry"),
            "{e:?}"
        );
        plan.limit = None;
        plan.scenes.clear();
        let e = made(Stream::Art, &plan).unwrap_err();
        assert!(e[0].contains("has nothing for `scenes`"), "{e:?}");
    }

    fn actors() -> Vec<Actor> {
        vec![
            Actor {
                name: "hero".into(),
                sprites: vec!["sprite-hero-01@0".into(), "sprite-hero-02@0".into()],
                depth: 2,
                figures: vec![Figure {
                    name: "hero-whole".into(),
                    anchors: vec!["sprite-hero-01@0".into()],
                    ..Figure::default()
                }],
                ..Actor::default()
            },
            Actor {
                name: "mug".into(),
                sprites: vec!["sprite-mug-0e".into()],
                ..Actor::default()
            },
        ]
    }

    const ART: &str = "\
gp-art 1
scale 8
# the mug
pic sprite-mug-0e art/mug.png 32 32 0 0

pic letter-A art/a.png 16 16 0 0
#+ text_say win YOU WIN
# The hall, as its screen draws it.
#+ room screen_hall sets=moss
#+ room_cells t01 tile=0x01
#+ room_react lamp pieces/hall/lamp.png when lit
pic sprite-hero-02@0 art/hero-02.png 32 32 0 0
# the hero whole
#+ sprite hero-whole depth 2
#+ sprite_anchor hero-whole sprite-hero-01@0
stage 8 40 30
stage_piece door pieces/door.png 64 64
#+ scene credits scenes/credits.txt
# the end
";

    fn build(plan: &Plan, a: &[Actor], r: &[Room], s: Stream) -> String {
        assemble(
            s,
            &Records {
                plan,
                actors: a,
                rooms: r,
                behaviours: &[],
                data: None,
                view: None,
                layers: &[],
            },
        )
        .unwrap()
        .unwrap()
    }

    #[test]
    fn a_cut_of_art_txt_puts_each_line_on_its_record_and_assembles_to_the_same_bytes() {
        let mut a = actors();
        let c = cut(Stream::Art, ART, &a, &[], BTreeSet::new(), &BTreeMap::new()).unwrap();
        assert_eq!(
            c.order,
            vec![
                "theme",
                "actor mug",
                "room text",
                "room screen_hall",
                "actor hero",
                "figure hero-whole",
                "room stage",
                "theme"
            ]
        );
        assert_eq!(
            c.held["room text"][0].lines,
            "\npic letter-A art/a.png 16 16 0 0\n#+ text_say win YOU WIN"
        );
        assert_eq!(
            c.held["actor hero"][0].lines,
            "pic sprite-hero-02@0 art/hero-02.png 32 32 0 0\n# the hero whole"
        );
        assert_eq!(
            c.held["theme"][1].lines,
            "#+ scene credits scenes/credits.txt\n# the end"
        );
        let (mut plan, mut rooms) = (Plan::default(), Vec::new());
        apply(&[(Stream::Art, c)], &mut plan, &mut a, &mut rooms);
        let names: Vec<&str> = rooms.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["screen_hall", "stage", "text"]);
        assert_eq!(rooms[0].behaviours().len(), 1);
        assert_eq!(
            plan.exceptions(),
            vec!["gp-art 1", "scale 8", "#+ scene credits scenes/credits.txt"]
        );
        assert_eq!(build(&plan, &a, &rooms, Stream::Art), ART);
        // A hand edit of the built file is not what the records make.
        assert_ne!(
            build(&plan, &a, &rooms, Stream::Art),
            ART.replace("32 32 0 0", "32 32 1 0")
        );
        // A figure's lines are made from its actor: its depth moves them.
        a[0].depth = 3;
        assert!(build(&plan, &a, &rooms, Stream::Art).contains("#+ sprite hero-whole depth 3\n"));
    }

    /// GitHub issue 276: `gp theme build --take` cuts art.txt again; a
    /// recolour line an actor's record holds, of a sprite named with no
    /// bank that no record lists, stays in that record and does not go to
    /// the theme's own lines (nor to another actor that draws the sprite
    /// in a bank). A line no record held is placed as before.
    #[test]
    fn a_recolour_line_stays_in_the_record_it_came_from() {
        let mut a = actors();
        a.push(Actor {
            name: "toad".into(),
            sprites: vec!["sprite-hero-02@1".into()],
            ..Actor::default()
        });
        a[1].art.push(Chunk {
            lines: "#+ recolor sprite-cup-dd 2=- 4=-\n#+ recolor sprite-hero-02 9=-".into(),
        });
        let art = ART.replace(
            "pic sprite-mug-0e art/mug.png 32 32 0 0\n",
            "pic sprite-mug-0e art/mug.png 32 32 0 0\n#+ recolor sprite-cup-dd 2=- 4=-\n#+ recolor sprite-hero-02 9=-\n",
        );
        let c = cut(
            Stream::Art,
            &art,
            &a,
            &[],
            BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(
            c.held["actor mug"][0].lines,
            "# the mug\npic sprite-mug-0e art/mug.png 32 32 0 0\n#+ recolor sprite-cup-dd 2=- 4=-\n#+ recolor sprite-hero-02 9=-",
            "{:?}",
            c.held
        );
        assert!(
            c.held["theme"]
                .iter()
                .all(|ch| !ch.lines.contains("recolor")),
            "{:?}",
            c.held["theme"]
        );
        // Taken onto the records, they make the same bytes again.
        let (mut plan, mut rooms) = (Plan::default(), Vec::new());
        apply(&[(Stream::Art, c)], &mut plan, &mut a, &mut rooms);
        assert_eq!(build(&plan, &a, &rooms, Stream::Art), art);
        // A line no record held: the theme's, as before.
        let fresh = actors();
        let c = cut(
            Stream::Art,
            &art,
            &fresh,
            &[],
            BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert!(
            c.held["theme"]
                .iter()
                .any(|ch| ch.lines.contains("#+ recolor sprite-cup-dd")),
            "{:?}",
            c.held
        );
    }

    #[test]
    fn a_line_added_to_a_record_lands_after_its_last_chunk_and_a_new_figure_after_the_last() {
        let mut a = actors();
        let c = cut(Stream::Art, ART, &a, &[], BTreeSet::new(), &BTreeMap::new()).unwrap();
        let (mut plan, mut rooms) = (Plan::default(), Vec::new());
        apply(&[(Stream::Art, c)], &mut plan, &mut a, &mut rooms);
        a[1].art.push(Chunk {
            lines: "pic sprite-mug-0f art/mug-0f.png 32 32 0 0".into(),
        });
        a[1].figures.push(Figure {
            name: "mug-whole".into(),
            ..Figure::default()
        });
        let text = build(&plan, &a, &rooms, Stream::Art);
        assert!(
            text.contains("pic sprite-mug-0e art/mug.png 32 32 0 0\npic sprite-mug-0f art/mug-0f.png 32 32 0 0\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "#+ sprite_anchor hero-whole sprite-hero-01@0\n#+ sprite mug-whole\nstage 8 40 30\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_figure_whose_lines_differ_from_its_actors_or_are_apart_is_refused() {
        let a = actors();
        let edited = ART.replace("hero-whole depth 2", "hero-whole depth 9");
        let e = cut(
            Stream::Art,
            &edited,
            &a,
            &[],
            BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert!(e.contains("its actor hero makes"), "{e}");
        let apart = ART.replace(
            "#+ sprite_anchor hero-whole sprite-hero-01@0\n",
            "# between\n#+ sprite_anchor hero-whole sprite-hero-01@0\n",
        );
        let e = cut(
            Stream::Art,
            &apart,
            &a,
            &[],
            BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert!(e.contains("two places"), "{e}");
    }

    #[test]
    fn the_side_facts_go_on_the_records_of_the_pictures_they_name() {
        let mut a = actors();
        let made = "\
gp-made-from 1
# where each picture came from
sheets sheets.json
cell sheet-01 R01 sprite-hero-01@0 sprite-hero-02@0
placed sprite-mug-0e
placed letter-A letter-B
placed screen_hall
fit model nothing-known
";
        let checks = "gp-frame-checks 1\nsprite-hero-02@0 R01 abc ok\nsprite-mug-0e M01 def empty: nothing drawn\n";
        let rooms_named: BTreeSet<String> = ["screen_hall".to_owned()].into();
        let m = cut(
            Stream::MadeFrom,
            made,
            &a,
            &[],
            rooms_named.clone(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(
            m.order,
            vec![
                "theme",
                "actor hero",
                "actor mug",
                "room text",
                "room screen_hall",
                "theme"
            ]
        );
        let f = cut(
            Stream::FrameChecks,
            checks,
            &a,
            &[],
            rooms_named,
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(f.order, vec!["theme", "actor hero", "actor mug"]);
        let (mut plan, mut rooms) = (Plan::default(), Vec::new());
        apply(
            &[(Stream::MadeFrom, m), (Stream::FrameChecks, f)],
            &mut plan,
            &mut a,
            &mut rooms,
        );
        assert_eq!(build(&plan, &a, &rooms, Stream::MadeFrom), made);
        assert_eq!(build(&plan, &a, &rooms, Stream::FrameChecks), checks);
        assert_eq!(a[0].frame_checks[0].lines, "sprite-hero-02@0 R01 abc ok");
        // No art.txt was cut: the plan doesn't build it.
        let r = Records {
            plan: &plan,
            actors: &a,
            rooms: &rooms,
            behaviours: &[],
            data: None,
            view: None,
            layers: &[],
        };
        assert_eq!(assemble(Stream::Art, &r), Ok(None));
    }

    #[test]
    fn an_entry_naming_no_record_or_a_chunk_past_the_records_is_a_problem() {
        let plan = Plan {
            art_order: "actor ghost\ntheme\ntheme\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1".into(),
            }],
            ..Plan::default()
        };
        let e = assemble(
            Stream::Art,
            &Records {
                plan: &plan,
                actors: &[],
                rooms: &[],
                behaviours: &[],
                data: None,
                view: None,
                layers: &[],
            },
        )
        .unwrap_err();
        assert_eq!(e.len(), 2, "{e:?}");
        assert!(e[0].contains("no record actor ghost"), "{e:?}");
        assert!(e[1].contains("holds 1 chunk of art.txt"), "{e:?}");
    }

    #[test]
    fn a_behaviours_lines_are_made_from_it_and_cut_back_to_it() {
        use crate::actor::{DepthOn, Input};
        use crate::behaviour::{Behaviour, Frame};
        let mut a = actors();
        a[0].figures[0].inputs.push(Input {
            name: "waving".into(),
            kind: "pose".into(),
            builds: vec!["sprite-hero-01@0".into()],
            ..Input::default()
        });
        let wave = Behaviour {
            name: "hero-wave".into(),
            actor: "hero".into(),
            sprite: "sprite-hero-02@0".into(),
            frames: vec![Frame {
                art: "art/wave.png".into(),
                size: [32, 32],
                at: [0, 0],
                from: Some(0),
                to: Some(8),
                transform: None,
            }],
            figure: "hero-whole".into(),
            on: vec!["waving".into()],
            depth: 1,
            ..Behaviour::default()
        };
        let bs = vec![wave];
        assert!(crate::behaviour::problems(&bs, &a).is_empty());
        let fig = actor::figure_lines_with(
            &a[0].figures[0],
            2,
            &[DepthOn {
                depth: 1,
                on: vec!["waving".into()],
            }],
        );
        let art = format!(
            "gp-art 1\n# the hero waves\ntimed sprite-hero-02@0 0 8 art/wave.png 32 32 0 0\n{}\n",
            fig.join("\n")
        );
        assert!(
            art.contains("#+ sprite_depth hero-whole 3 on waving\n"),
            "{art}"
        );
        let c = cut(
            Stream::Art,
            &art,
            &a,
            &bs,
            BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(
            c.order,
            [
                "theme",
                "actor hero",
                "behaviour hero-wave",
                "figure hero-whole"
            ]
        );
        let (mut plan, mut rooms) = (Plan::default(), Vec::new());
        apply(&[(Stream::Art, c)], &mut plan, &mut a, &mut rooms);
        let made = assemble(
            Stream::Art,
            &Records {
                plan: &plan,
                actors: &a,
                rooms: &rooms,
                behaviours: &bs,
                data: None,
                view: None,
                layers: &[],
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(made, art);
        // A change to the behaviour changes the built lines.
        let mut moved = bs.clone();
        moved[0].frames[0].to = Some(9);
        let made = assemble(
            Stream::Art,
            &Records {
                plan: &plan,
                actors: &a,
                rooms: &rooms,
                behaviours: &moved,
                data: None,
                view: None,
                layers: &[],
            },
        )
        .unwrap()
        .unwrap();
        assert!(made.contains("timed sprite-hero-02@0 0 9 "), "{made}");
    }
}
