//! A ladder: an ordered list of stages over what a subject has produced
//! (GitHub issue 116, section 3; docs/progress.md, "A ROM theme's
//! ladder").
//!
//! A stage is a question asked of data gp already keeps, with the count
//! the answer gives, what is not done and the one step that moves it. A
//! ladder keeps nothing: whoever builds one reads the data and derives
//! every stage and step again on each call, so a position can't be wrong
//! and a restart loses nothing. This module is the shape and its text;
//! what a stage asks is its ladder's (crate::theme_ladder is the first).

use serde::{Deserialize, Serialize};

/// How many of a stage's not-done things the text lists; the JSON has all.
pub(crate) const SHOWN: usize = 5;

/// Who does a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// gp alone: a command and a check, no judgment.
    Gp,
    Agent,
    Person,
}

impl Who {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Who::Gp => "gp alone",
            Who::Agent => "your agent",
            Who::Person => "you",
        }
    }
}

/// The one step that moves a stage: a command or a place on the page, who
/// does it and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Next {
    pub who: Who,
    /// What to do, in a sentence.
    pub says: String,
    /// Why this step: what of the stage it moves.
    pub why: String,
    /// The command, when the step is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
    /// The place on the page, when the step is done there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// One stage of a ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub n: usize,
    pub key: String,
    pub name: String,
    /// What the stage asks of the data, and so when it is done.
    pub question: String,
    /// Whether anything gp keeps answers the question today.
    pub measured: bool,
    /// Why not, and what would measure it; empty for a measured stage.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub not_measured: String,
    /// `done` of `total` of `unit`; both 0 for a stage not measured.
    pub done: usize,
    pub total: usize,
    pub unit: String,
    /// Measured, with nothing left.
    pub finished: bool,
    /// What the count rests on or leaves out, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Everything not done, each in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_done: Vec<String>,
    /// The step that moves it; None for a finished stage and for one
    /// that is not measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Next>,
}

impl Stage {
    /// A measured stage: `done` is `total` less what is not done.
    pub(crate) fn counted(
        key: &str,
        name: &str,
        question: &str,
        unit: &str,
        total: usize,
        not_done: Vec<String>,
    ) -> Stage {
        Stage {
            n: 0,
            key: key.to_owned(),
            name: name.to_owned(),
            question: question.to_owned(),
            measured: true,
            not_measured: String::new(),
            done: total.saturating_sub(not_done.len()),
            total,
            unit: unit.to_owned(),
            finished: not_done.is_empty(),
            notes: Vec::new(),
            not_done,
            next: None,
        }
    }

    /// A stage nothing answers yet, with why and what would measure it.
    pub(crate) fn not_measured(key: &str, name: &str, question: &str, why: &str) -> Stage {
        Stage {
            n: 0,
            key: key.to_owned(),
            name: name.to_owned(),
            question: question.to_owned(),
            measured: false,
            not_measured: why.to_owned(),
            done: 0,
            total: 0,
            unit: String::new(),
            finished: false,
            notes: Vec::new(),
            not_done: Vec::new(),
            next: None,
        }
    }

    pub(crate) fn note(mut self, n: impl Into<String>) -> Stage {
        self.notes.push(n.into());
        self
    }

    /// The step, kept only while the stage has something left.
    pub(crate) fn step(mut self, next: impl FnOnce() -> Next) -> Stage {
        if self.measured && !self.finished {
            self.next = Some(next());
        }
        self
    }

    /// `3 of 8 pictures`, or `not measured yet`.
    pub(crate) fn count(&self) -> String {
        if self.measured {
            format!("{} of {} {}", self.done, self.total, self.unit)
        } else {
            "not measured yet".to_owned()
        }
    }
}

/// A subject's ladder, as derived on this call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ladder {
    /// What it is about: `GAME/THEME`.
    pub subject: String,
    /// Which ladder: `rom theme`.
    pub kind: String,
    pub stages: Vec<Stage>,
    /// The first measured stage with something left, by its key; None
    /// when every measured stage is finished.
    pub first_unfinished: Option<String>,
    /// That stage's step.
    pub next: Option<Next>,
    /// What the whole ladder rests on: where its data was read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<String>,
}

impl Ladder {
    /// Numbers the stages and finds the first unfinished one.
    pub(crate) fn of(subject: &str, kind: &str, mut stages: Vec<Stage>, read: Vec<String>) -> Self {
        for (i, s) in stages.iter_mut().enumerate() {
            s.n = i + 1;
        }
        let first = stages.iter().find(|s| s.measured && !s.finished);
        Ladder {
            subject: subject.to_owned(),
            kind: kind.to_owned(),
            first_unfinished: first.map(|s| s.key.clone()),
            next: first.and_then(|s| s.next.clone()),
            stages,
            read,
        }
    }

    pub fn first(&self) -> Option<&Stage> {
        let key = self.first_unfinished.as_deref()?;
        self.stages.iter().find(|s| s.key == key)
    }

    fn counts(&self) -> (usize, usize, usize) {
        let done = self.stages.iter().filter(|s| s.finished).count();
        let unmeasured = self.stages.iter().filter(|s| !s.measured).count();
        (done, self.stages.len() - done - unmeasured, unmeasured)
    }
}

/// A step's lines: who and what, the command or the page, and why.
pub(crate) fn next_lines(n: &Next) -> Vec<String> {
    let mut out = vec![format!("Next ({}): {}", n.who.words(), n.says)];
    if let Some(c) = &n.cli {
        out.push(format!("  in a terminal: {c}"));
    }
    if let Some(p) = &n.page {
        out.push(format!("  on the page: {p}"));
    }
    out.push(format!("  why: {}", n.why));
    out
}

/// Where the ladder stands, in a sentence: the first unfinished stage
/// with its count, or that every measured stage is finished.
pub fn stands(l: &Ladder) -> String {
    let (done, _, unmeasured) = l.counts();
    match l.first() {
        Some(s) => format!("First unfinished: {}. {}, {}.", s.n, s.name, s.count()),
        None if unmeasured == 0 => format!("Every stage is done ({done} of {done})."),
        None => format!(
            "Every stage that is measured is done ({done} of {}); {unmeasured} {} not measured yet, so the ladder is not finished.",
            l.stages.len(),
            if unmeasured == 1 { "is" } else { "are" }
        ),
    }
}

/// The ladder as a terminal prints it: each stage with its count, what it
/// asks, its notes and what is not done (the first [`SHOWN`]), then the
/// first unfinished stage and its step.
pub fn text(l: &Ladder) -> String {
    let (done, left, unmeasured) = l.counts();
    let mut out = vec![format!(
        "{}: a {}'s ladder, {} stages ({done} done, {left} not done, {unmeasured} not measured yet)",
        l.subject,
        l.kind,
        l.stages.len()
    )];
    out.extend(l.read.iter().map(|r| format!("read: {r}")));
    for s in &l.stages {
        out.push(String::new());
        out.push(format!(
            "{:>2}. {}: {}{}",
            s.n,
            s.name,
            s.count(),
            match (s.measured, s.finished) {
                (false, _) => "",
                (true, true) => ", done",
                (true, false) => ", not done",
            }
        ));
        out.push(format!("    asks: {}", s.question));
        if !s.measured {
            out.push(format!("    {}", s.not_measured));
        }
        out.extend(s.notes.iter().map(|n| format!("    note: {n}")));
        out.extend(
            s.not_done
                .iter()
                .take(SHOWN)
                .map(|n| format!("    not done: {n}")),
        );
        if s.not_done.len() > SHOWN {
            out.push(format!(
                "    and {} more (--json lists all)",
                s.not_done.len() - SHOWN
            ));
        }
    }
    out.push(String::new());
    out.push(stands(l));
    if let Some(n) = &l.next {
        out.extend(next_lines(n));
    }
    out.join("\n")
}

/// Only the first unfinished stage and its step (`--next`).
pub fn next_text(l: &Ladder) -> String {
    let mut out = vec![format!("{}, a {}: {}", l.subject, l.kind, stands(l))];
    if let Some(n) = &l.next {
        out.extend(next_lines(n));
    }
    out.join("\n")
}

/// The file in a subject's source folder that keeps each kept run's
/// counts, a line a run (GitHub issue 316).
pub const KEPT_FILE: &str = "ladder.jsonl";

/// One stage's count in a kept run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptStage {
    pub key: String,
    pub measured: bool,
    pub done: usize,
    pub total: usize,
}

/// A kept run: every stage's count at a time. The ladder is still derived
/// on each call; a kept run is only what a later one is compared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    #[serde(rename = "gp-ladder")]
    pub version: u32,
    pub at_ms: u64,
    pub stages: Vec<KeptStage>,
}

impl Kept {
    pub fn of(l: &Ladder, at_ms: u64) -> Kept {
        Kept {
            version: 1,
            at_ms,
            stages: l
                .stages
                .iter()
                .map(|s| KeptStage {
                    key: s.key.clone(),
                    measured: s.measured,
                    done: s.done,
                    total: s.total,
                })
                .collect(),
        }
    }
}

/// The last kept run in `file`, or None when there is no file or no line.
pub fn last_kept(file: &std::path::Path) -> anyhow::Result<Option<Kept>> {
    use anyhow::Context as _;
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", file.display())),
    };
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| {
            serde_json::from_str(l)
                .with_context(|| format!("the last line of {} is not a kept run", file.display()))
        })
        .transpose()
}

/// Adds `k` to `file` as its last line.
pub fn keep(file: &std::path::Path, k: &Kept) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use std::io::Write as _;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .with_context(|| format!("opening {}", file.display()))?;
    writeln!(f, "{}", serde_json::to_string(k)?)
        .with_context(|| format!("writing {}", file.display()))
}

/// One stage now against a kept run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub n: usize,
    pub key: String,
    pub name: String,
    pub unit: String,
    pub measured: bool,
    pub done: usize,
    pub total: usize,
    /// The kept run's count, when it measured the stage.
    pub was: Option<(usize, usize)>,
    /// It has more left than it had, or it was measured and is not now.
    pub fell: bool,
    /// Its count is not the kept run's.
    pub changed: bool,
}

/// A ladder against the last kept run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Since {
    pub at_ms: u64,
    pub day: String,
    pub stages: Vec<Change>,
    /// The keys of the stages that fell.
    pub fell: Vec<String>,
}

/// Each stage of `l` against the kept run `was`. A stage fell when it has
/// more left (total less done) than the kept run had, so new pictures that
/// come with what they need are no fall, or when the kept run measured it
/// and this one does not. A stage the kept run does not name is new and
/// neither fell nor changed.
pub fn since(l: &Ladder, was: &Kept) -> Since {
    let stages: Vec<Change> = l
        .stages
        .iter()
        .map(|s| {
            let k = was.stages.iter().find(|k| k.key == s.key);
            let before = k.filter(|k| k.measured).map(|k| (k.done, k.total));
            let fell = match (before, s.measured) {
                (Some((d, t)), true) => s.total.saturating_sub(s.done) > t.saturating_sub(d),
                (Some(_), false) => true,
                (None, _) => false,
            };
            let changed = k.is_some_and(|k| {
                k.measured != s.measured || (s.measured && (k.done, k.total) != (s.done, s.total))
            });
            Change {
                n: s.n,
                key: s.key.clone(),
                name: s.name.clone(),
                unit: s.unit.clone(),
                measured: s.measured,
                done: s.done,
                total: s.total,
                was: before,
                fell,
                changed,
            }
        })
        .collect();
    Since {
        at_ms: was.at_ms,
        day: gp_theme_records::verdict::day_of_ms(was.at_ms),
        fell: stages
            .iter()
            .filter(|c| c.fell)
            .map(|c| c.key.clone())
            .collect(),
        stages,
    }
}

/// The comparison's lines: each stage whose count changed, the ones that
/// fell marked, or that nothing changed.
pub fn since_text(s: &Since) -> Vec<String> {
    let mut out = vec![format!("Since the run kept on {}:", s.day)];
    let now = |c: &Change| {
        if c.measured {
            format!("{} of {} {}", c.done, c.total, c.unit)
        } else {
            "not measured".to_owned()
        }
    };
    for c in s.stages.iter().filter(|c| c.changed) {
        let was = match c.was {
            Some((d, t)) => format!("{d} of {t}"),
            None => "not measured".to_owned(),
        };
        let left = |d: usize, t: usize| t.saturating_sub(d);
        let moved = match (c.was, c.measured) {
            (Some((d, t)), true) => {
                let (a, b) = (left(d, t), left(c.done, c.total));
                format!(", {b} left, was {a}")
            }
            _ => String::new(),
        };
        out.push(format!(
            "  {}{:>2}. {}: {} (was {was}){moved}",
            if c.fell { "FELL " } else { "" },
            c.n,
            c.name,
            now(c)
        ));
    }
    if out.len() == 1 {
        out.push("  no stage's count changed".to_owned());
    }
    if !s.fell.is_empty() {
        out.push(format!(
            "{} {} fell: fix that before anything else",
            s.fell.len(),
            if s.fell.len() == 1 { "stage" } else { "stages" }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(who: Who) -> Next {
        Next {
            who,
            says: "Do it.".into(),
            why: "two are left.".into(),
            cli: Some("gp noop".into()),
            page: None,
        }
    }

    /// The first measured stage with something left is the ladder's, with
    /// its step; a finished stage and one not measured keep no step, and
    /// a stage not measured is never the first unfinished one.
    #[test]
    fn the_first_measured_stage_with_something_left_is_the_ladders() {
        let stages = vec![
            Stage::counted("a", "A", "is a done?", "things", 3, Vec::new()).step(|| step(Who::Gp)),
            Stage::not_measured("b", "B", "is b done?", "nothing says. A record would."),
            Stage::counted(
                "c",
                "C",
                "is c done?",
                "things",
                4,
                vec!["x: open".into(), "y: open".into()],
            )
            .note("z is left out")
            .step(|| step(Who::Person)),
            Stage::counted("d", "D", "is d done?", "things", 1, vec!["w".into()])
                .step(|| step(Who::Agent)),
        ];
        let l = Ladder::of("g/t", "made-up", stages, vec!["a folder".into()]);
        assert_eq!(l.first_unfinished.as_deref(), Some("c"));
        assert_eq!(l.next, Some(step(Who::Person)));
        assert_eq!(
            l.stages.iter().map(|s| s.n).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert!(l.stages[0].next.is_none() && l.stages[1].next.is_none());
        assert_eq!(l.stages[3].next, Some(step(Who::Agent)));
        assert_eq!((l.stages[2].done, l.stages[2].total), (2, 4));
        assert_eq!(
            text(&l),
            "g/t: a made-up's ladder, 4 stages (1 done, 2 not done, 1 not measured yet)
read: a folder

 1. A: 3 of 3 things, done
    asks: is a done?

 2. B: not measured yet
    asks: is b done?
    nothing says. A record would.

 3. C: 2 of 4 things, not done
    asks: is c done?
    note: z is left out
    not done: x: open
    not done: y: open

 4. D: 0 of 1 things, not done
    asks: is d done?
    not done: w

First unfinished: 3. C, 2 of 4 things.
Next (you): Do it.
  in a terminal: gp noop
  why: two are left."
        );
        assert_eq!(
            next_text(&l),
            "g/t, a made-up: First unfinished: 3. C, 2 of 4 things.
Next (you): Do it.
  in a terminal: gp noop
  why: two are left."
        );
    }

    /// With every measured stage finished there is no step, and a ladder
    /// that has a stage not measured does not say it is finished.
    #[test]
    fn a_ladder_with_a_stage_not_measured_is_never_called_finished() {
        let done = || Stage::counted("a", "A", "is a done?", "things", 0, Vec::new());
        let l = Ladder::of(
            "g/t",
            "made-up",
            vec![
                done(),
                Stage::not_measured("b", "B", "is b done?", "nothing says."),
            ],
            Vec::new(),
        );
        assert_eq!((l.first_unfinished.as_deref(), &l.next), (None, &None));
        assert!(l.stages[0].finished, "nothing to do is done");
        assert_eq!(
            stands(&l),
            "Every stage that is measured is done (1 of 2); 1 is not measured yet, so the ladder is not finished."
        );
        assert!(text(&l).ends_with(&stands(&l)));
        let l = Ladder::of("g/t", "made-up", vec![done()], Vec::new());
        assert_eq!(stands(&l), "Every stage is done (1 of 1).");
    }

    /// The text lists the first few things not done and says how many
    /// more there are; the stage keeps them all.
    #[test]
    fn the_text_caps_what_is_not_done_and_says_how_many_more() {
        let left: Vec<String> = (0..SHOWN + 3).map(|i| format!("p{i}")).collect();
        let l = Ladder::of(
            "g/t",
            "made-up",
            vec![Stage::counted("a", "A", "?", "things", 20, left.clone())],
            Vec::new(),
        );
        let t = text(&l);
        assert_eq!(t.matches("    not done: ").count(), SHOWN);
        assert!(t.contains("    and 3 more (--json lists all)\n"), "{t}");
        assert_eq!(l.stages[0].not_done, left);
    }
}
