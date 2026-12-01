//! `gp theme character` and `gp theme cast`: a theme's pictures made in the
//! owner's order (scenery, then items, then characters) from one plan file,
//! cast.toml (docs/theme-kit.md, "Casting"). Each entry of the plan is one
//! run of `gp theme generate --enhance` over its cells: the same engine, its
//! ledger, budget and refusals, for a room's pieces, an item and a
//! character alike. A character differs in one rule: its first cell is made
//! alone, and every other cell only once the person has approved that one
//! and the plan names it (`approved`), as its only character reference.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Parser;
use gp_evidence::Paths;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_generate::GenerateArgs;

/// What an entry is, in the order the cast makes them (the owner's,
/// 2026-11-16): the rooms first, then the things in them, then the
/// characters, drawn to fit the finished rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub enum Kind {
    Scenery,
    Item,
    Character,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Scenery => "scenery",
            Kind::Item => "item",
            Kind::Character => "character",
        }
    }
}

/// cast.toml. Paths in it are from the plan's own folder.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The style card, as `gp theme generate --style`.
    pub style: String,
    /// The sheets folder `gp theme sheet` wrote.
    pub sheets: Option<PathBuf>,
    /// The run folder every entry shares (one ledger, one budget).
    pub run: Option<PathBuf>,
    /// The theme folder the pictures go into (`--theme`).
    pub theme: Option<PathBuf>,
    /// The folder `gp theme look sheet` wrote (`--sheet`).
    pub sheet: Option<PathBuf>,
    /// The model every entry is redrawn on, unless the entry names one.
    pub model: Option<String>,
    /// The words sent with every piece, unless the entry has its own.
    pub words: Option<String>,
    #[serde(default)]
    pub scenery: Vec<Entry>,
    #[serde(default)]
    pub item: Vec<Entry>,
    #[serde(default)]
    pub character: Vec<Entry>,
}

/// One room's pieces, one item or one character: the cells it makes and
/// what goes with them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    /// Its cells (or slots) in sheets.json, as `--only`.
    pub only: Vec<String>,
    pub words: Option<String>,
    pub model: Option<String>,
    /// Pictures of the theme's own for the style (`TAG=FILE`, `--ref`).
    #[serde(default, rename = "ref")]
    pub refs: Vec<String>,
    #[serde(default)]
    pub shape: Vec<String>,
    #[serde(default)]
    pub swap: Vec<String>,
    #[serde(default)]
    pub leave_out: Vec<String>,
    #[serde(rename = "box")]
    pub part_box: Option<String>,
    pub rotate: Option<u32>,
    pub slices: Option<u32>,
    #[serde(default)]
    pub gray: bool,
    /// A character's cell made first, alone, for the person to approve
    /// (default: its first cell).
    pub first: Option<String>,
    /// A character's approved frame, `TAG=FILE`: every cell is then made
    /// with it as the only character reference (`--character`).
    pub approved: Option<String>,
}

impl Plan {
    pub fn read(file: &Path) -> Result<Self> {
        let s =
            std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let p: Plan =
            toml::from_str(&s).with_context(|| format!("{} isn't a cast plan", file.display()))?;
        let mut seen = std::collections::BTreeSet::new();
        for (kind, e) in p.entries() {
            if !seen.insert(e.name.as_str()) {
                bail!("{}: two entries are named `{}`", file.display(), e.name);
            }
            if e.only.is_empty() {
                bail!(
                    "{}: {} `{}` names no cells (only = [...])",
                    file.display(),
                    kind.word(),
                    e.name
                );
            }
            if kind != Kind::Character && (e.approved.is_some() || e.first.is_some()) {
                bail!(
                    "{}: {} `{}` has approved or first, which only a character has: an item or a room's piece keeps the theme's look by ref",
                    file.display(),
                    kind.word(),
                    e.name
                );
            }
            if let Some(f) = &e.first
                && !e.only.contains(f)
            {
                bail!(
                    "{}: character `{}`'s first cell {f} isn't one of its cells",
                    file.display(),
                    e.name
                );
            }
        }
        Ok(p)
    }

    /// Every entry with its kind, in the cast's order: scenery, items,
    /// characters, each kind in the plan's order.
    pub fn entries(&self) -> impl Iterator<Item = (Kind, &Entry)> {
        self.scenery
            .iter()
            .map(|e| (Kind::Scenery, e))
            .chain(self.item.iter().map(|e| (Kind::Item, e)))
            .chain(self.character.iter().map(|e| (Kind::Character, e)))
    }
}

/// What every step is given from the command line.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct Pass {
    /// Print each step's calls and credits; make none.
    #[arg(long)]
    pub dry_run: bool,
    /// Make the paid calls without asking.
    #[arg(long)]
    pub yes: bool,
    /// Stop before a call would take the run past this many credits (the
    /// run folder is the plan's, so this is the whole cast's).
    #[arg(long, value_name = "CREDITS")]
    pub budget: Option<u32>,
    /// Make the selected cells again even when the ledger has them.
    #[arg(long)]
    pub again: bool,
}

/// `gp theme character`.
#[derive(clap::Args, Debug, Clone)]
pub struct CharacterArgs {
    /// A template directory, or a template id under ./templates.
    pub game: PathBuf,
    /// The cast plan (cast.toml). Without it, each character named goes
    /// through the character flow (docs/theme-kit.md, "A character, step
    /// by step").
    #[arg(long)]
    pub plan: Option<PathBuf>,
    /// The characters (and, with --plan, items) to make, by name in the
    /// plan or the words file's `[[art.cast]]`.
    #[arg(required = true)]
    pub names: Vec<String>,
    #[command(flatten)]
    pub pass: Pass,
    #[command(flatten)]
    pub flow: crate::theme_character::FlowArgs,
}

/// `gp theme cast`.
#[derive(clap::Args, Debug, Clone)]
pub struct CastArgs {
    /// A template directory, or a template id under ./templates.
    pub game: PathBuf,
    /// The cast plan (cast.toml). Without it, every cast member the sheets'
    /// cells name goes through the character flow in turn.
    #[arg(long)]
    pub plan: Option<PathBuf>,
    /// With --plan: only these kinds (repeatable); the order stays
    /// scenery, items, characters.
    #[arg(long, value_enum)]
    pub kind: Vec<Kind>,
    #[command(flatten)]
    pub pass: Pass,
    #[command(flatten)]
    pub flow: crate::theme_character::FlowArgs,
}

/// The flow's options are refused with a plan, which names its own.
fn plan_only(flow: &crate::theme_character::FlowArgs) -> Result<()> {
    let given = flow.given();
    if !given.is_empty() {
        bail!(
            "{} {} the character flow's, without --plan: a plan names its own folders",
            given.join(", "),
            if given.len() == 1 { "is" } else { "are" }
        );
    }
    Ok(())
}

/// One entry's run of `gp theme generate`.
#[derive(Debug, Clone)]
pub struct Step {
    pub kind: Kind,
    pub name: String,
    /// Its words after `gp theme`, to run it alone.
    pub argv: Vec<String>,
    pub args: GenerateArgs,
    /// What the person does next, for a character still to approve.
    pub note: Option<String>,
}

#[derive(Parser)]
#[command(name = "generate")]
struct Generate {
    #[command(flatten)]
    a: GenerateArgs,
}

/// A path from the plan, from the plan's folder.
fn from(base: &Path, p: &Path) -> String {
    if p.is_absolute() {
        p.display().to_string()
    } else {
        base.join(p).display().to_string()
    }
}

/// `TAG=FILE` (or `WHAT@TAG=FILE`) with FILE from the plan's folder.
fn tagged(base: &Path, w: &str, what: &str) -> Result<String> {
    let (tag, file) = w
        .split_once('=')
        .ok_or_else(|| anyhow!("{what} takes TAG=FILE, not `{w}`"))?;
    Ok(format!("{tag}={}", from(base, Path::new(file))))
}

/// The entry's step, as `gp theme generate --enhance` takes it.
fn step(plan: &Plan, base: &Path, game: &Path, kind: Kind, e: &Entry, pass: &Pass) -> Result<Step> {
    let mut v: Vec<String> = vec![
        "generate".into(),
        game.display().to_string(),
        "--enhance".into(),
    ];
    let mut put = |k: &str, val: String| {
        v.push(k.into());
        v.push(val);
    };
    put("--style", plan.style.clone());
    for (k, p) in [
        ("--sheets", &plan.sheets),
        ("--run", &plan.run),
        ("--theme", &plan.theme),
        ("--sheet", &plan.sheet),
    ] {
        if let Some(p) = p {
            put(k, from(base, p));
        }
    }
    if let Some(m) = e.model.as_ref().or(plan.model.as_ref()) {
        put("--enhance-model", m.clone());
    }
    if let Some(w) = e.words.as_ref().or(plan.words.as_ref()) {
        put("--enhance-words", w.clone());
    }
    let mut note = None;
    let only = match (kind, &e.approved) {
        (Kind::Character, None) => {
            let first = e.first.clone().unwrap_or_else(|| e.only[0].clone());
            if e.only.len() > 1 {
                note = Some(format!(
                    "character `{}`: only its first cell {first} is made; approve it, then give the picture as approved = \"TAG=FILE\" in the plan, and its other {} cells are made with it as their character",
                    e.name,
                    e.only.len() - 1
                ));
            }
            vec![first]
        }
        _ => e.only.clone(),
    };
    put("--only", only.join(","));
    for r in &e.refs {
        put("--ref", tagged(base, r, "ref")?);
    }
    for s in &e.shape {
        put("--shape", tagged(base, s, "shape")?);
    }
    if let Some(a) = &e.approved {
        put("--character", tagged(base, a, "approved")?);
    }
    for s in &e.swap {
        if !s.contains('@') {
            bail!("swap takes WHAT@TAG=FILE, not `{s}`");
        }
        put("--swap", tagged(base, s, "swap")?);
    }
    if !e.leave_out.is_empty() {
        put("--leave-out", e.leave_out.join(","));
    }
    if let Some(b) = &e.part_box {
        put("--box", b.clone());
    }
    if let Some(r) = e.rotate {
        put("--rotate", r.to_string());
    }
    if let Some(s) = e.slices {
        put("--slices", s.to_string());
    }
    if let Some(b) = pass.budget {
        put("--budget", b.to_string());
    }
    for (on, flag) in [
        (e.gray, "--gray"),
        (pass.dry_run, "--dry-run"),
        (pass.yes, "--yes"),
        (pass.again, "--again"),
    ] {
        if on {
            v.push(flag.into());
        }
    }
    let args = Generate::try_parse_from(&v)
        .map_err(|err| {
            anyhow!(
                "{} `{}` doesn't make a gp theme generate run: {err}",
                kind.word(),
                e.name
            )
        })?
        .a;
    Ok(Step {
        kind,
        name: e.name.clone(),
        argv: v,
        args,
        note,
    })
}

/// The steps for the named entries (none: every one), of the kinds given
/// (none: every kind), in the cast's order.
pub fn steps(
    plan: &Plan,
    base: &Path,
    game: &Path,
    names: &[String],
    kinds: &[Kind],
    pass: &Pass,
) -> Result<Vec<Step>> {
    let known: Vec<&str> = plan.entries().map(|(_, e)| e.name.as_str()).collect();
    if let Some(n) = names.iter().find(|n| !known.contains(&n.as_str())) {
        bail!("the plan has no entry `{n}`; it has {}", known.join(", "));
    }
    plan.entries()
        .filter(|(k, e)| {
            (names.is_empty() || names.contains(&e.name)) && (kinds.is_empty() || kinds.contains(k))
        })
        .map(|(k, e)| step(plan, base, game, k, e, pass))
        .collect()
}

fn plan_at(file: &Path) -> Result<(Plan, PathBuf)> {
    let plan = Plan::read(file)?;
    let base = file.parent().map(Path::to_owned).unwrap_or_default();
    Ok((plan, base))
}

/// Run the steps one after another, stopping at the first that fails.
fn go(steps: Vec<Step>, paths: &Paths) -> Result<Outcome> {
    let mut text = String::new();
    let mut done = Vec::new();
    let mut exit = 0;
    for s in steps {
        let line = format!("gp theme {}", s.argv.join(" "));
        text.push_str(&format!("== {} {}: {line}\n", s.kind.word(), s.name));
        let (code, said) = match crate::theme_generate::run(&s.args, paths) {
            Ok(o) => (o.exit, o.text),
            Err(e) => (2, format!("{e:#}")),
        };
        text.push_str(said.trim_end());
        text.push('\n');
        if let Some(n) = &s.note {
            text.push_str(&format!("next: {n}\n"));
        }
        done.push(json!({"kind": s.kind.word(), "name": s.name, "command": line, "exit": code, "next": s.note}));
        if code != 0 {
            text.push_str(&format!(
                "stopped at {} `{}`: the steps after it aren't run\n",
                s.kind.word(),
                s.name
            ));
            exit = code;
            break;
        }
    }
    Ok(Outcome {
        json: json!({"steps": Value::Array(done)}),
        text,
        exit,
    })
}

/// `gp theme character GAME --plan FILE NAME...`, or without a plan the
/// character flow for each NAME.
pub fn character(a: &CharacterArgs, paths: &Paths) -> Result<Outcome> {
    let Some(file) = &a.plan else {
        return crate::theme_character::run(&a.game, &a.names, &a.flow, &a.pass, paths);
    };
    plan_only(&a.flow)?;
    let (plan, base) = plan_at(file)?;
    if let Some((_, e)) = plan
        .entries()
        .find(|(k, e)| *k == Kind::Scenery && a.names.contains(&e.name))
    {
        bail!(
            "`{}` is scenery: a room's pieces are made by gp theme cast --kind scenery, before the items and characters",
            e.name
        );
    }
    go(steps(&plan, &base, &a.game, &a.names, &[], &a.pass)?, paths)
}

/// `gp theme cast GAME --plan FILE`, or without a plan the character flow
/// for each cast member.
pub fn cast(a: &CastArgs, paths: &Paths) -> Result<Outcome> {
    let Some(file) = &a.plan else {
        if !a.kind.is_empty() {
            bail!("--kind is the plan's: without --plan the cast is its characters");
        }
        return crate::theme_character::run(&a.game, &[], &a.flow, &a.pass, paths);
    };
    plan_only(&a.flow)?;
    let (plan, base) = plan_at(file)?;
    go(steps(&plan, &base, &a.game, &[], &a.kind, &a.pass)?, paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = r#"
style = "chalk"
sheets = "sheets"
theme = "/abs/theme"
model = "gen4_image_turbo"

[[character]]
name = "rooftop-runner"
only = ["D01", "D02", "D03"]
first = "D02"

[[character]]
name = "rooftop-cat"
only = ["E01", "E02"]
approved = "cat=approved/cat.png"
leave_out = ["sprite-cat-3"]
rotate = 90

[[item]]
name = "kite"
only = ["C01"]
ref = ["look=refs/board.png"]
swap = ["string@line=refs/line.png"]

[[scenery]]
name = "chimney"
only = ["A01", "A02"]
words = "a brick chimney piece"
model = "seedream5.5"
"#;

    fn plan() -> (tempfile::TempDir, Plan, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("cast.toml");
        std::fs::write(&f, PLAN).unwrap();
        let (p, base) = plan_at(&f).unwrap();
        (dir, p, base)
    }

    #[test]
    fn a_cast_makes_scenery_then_items_then_characters_through_generate() {
        let (_dir, p, base) = plan();
        let game = Path::new("templates/rooftop");
        let all = steps(
            &p,
            &base,
            game,
            &[],
            &[],
            &Pass {
                dry_run: true,
                ..Pass::default()
            },
        )
        .unwrap();
        let order: Vec<(Kind, &str)> = all.iter().map(|s| (s.kind, s.name.as_str())).collect();
        assert_eq!(
            order,
            [
                (Kind::Scenery, "chimney"),
                (Kind::Item, "kite"),
                (Kind::Character, "rooftop-runner"),
                (Kind::Character, "rooftop-cat"),
            ]
        );
        for s in &all {
            assert!(
                s.args.enhance && s.args.dry_run,
                "{} goes through generate --enhance",
                s.name
            );
            assert_eq!(s.args.style, "chalk");
            assert_eq!(
                s.args.sheets.as_deref(),
                Some(base.join("sheets").as_path())
            );
            assert_eq!(s.args.theme.as_deref(), Some(Path::new("/abs/theme")));
        }
        // The entry's own words and model, else the plan's.
        assert_eq!(
            all[0].args.enhance_words.as_deref(),
            Some("a brick chimney piece")
        );
        assert_eq!(all[0].args.enhance_model, "seedream5.5");
        assert_eq!(all[1].args.enhance_model, "gen4_image_turbo");
        assert_eq!(all[0].args.only, ["A01", "A02"]);
        // An item's references are from the plan's folder.
        let refs = base.join("refs");
        assert_eq!(
            all[1].args.with,
            [format!("look={}", refs.join("board.png").display())]
        );
        assert_eq!(
            all[1].args.swap,
            [format!("string@line={}", refs.join("line.png").display())]
        );
        assert!(all[1].args.character.is_empty() && all[1].note.is_none());
        // A character not yet approved: its first cell alone, and a next.
        assert_eq!(all[2].args.only, ["D02"]);
        assert!(all[2].args.character.is_empty());
        assert!(all[2].note.as_deref().unwrap().contains("approved"));
        // An approved one: every cell, with the approved frame.
        assert_eq!(all[3].args.only, ["E01", "E02"]);
        let cat = base.join("approved").join("cat.png");
        assert_eq!(all[3].args.character, [format!("cat={}", cat.display())]);
        assert_eq!(all[3].args.leave_out, ["sprite-cat-3"]);
        assert_eq!(all[3].args.rotate, 90);
        assert!(all[3].note.is_none());
        // Each step's words run it alone.
        assert_eq!(
            all[1].argv[..3],
            ["generate", "templates/rooftop", "--enhance"]
        );
    }

    #[test]
    fn a_cast_picks_entries_by_name_and_kind() {
        let (_dir, p, base) = plan();
        let game = Path::new("rooftop");
        let pass = Pass::default();
        let named = steps(
            &p,
            &base,
            game,
            &["rooftop-cat".into(), "kite".into()],
            &[],
            &pass,
        )
        .unwrap();
        let names: Vec<&str> = named.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["kite", "rooftop-cat"],
            "the cast's order, not the asked order"
        );
        let items = steps(&p, &base, game, &[], &[Kind::Item], &pass).unwrap();
        assert_eq!(items.len(), 1);
        let err = steps(&p, &base, game, &["hilltop".into()], &[], &pass)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("no entry `hilltop`") && err.contains("kite"),
            "{err}"
        );
    }

    #[test]
    fn a_cast_plan_is_refused_where_it_cant_be_run() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("cast.toml");
        for (bad, says) in [
            (
                "[[item]]\nname = \"a\"\nonly = [\"C01\"]\n[[character]]\nname = \"a\"\nonly = [\"D01\"]\n",
                "two entries",
            ),
            (
                "[[item]]\nname = \"a\"\nonly = [\"C01\"]\napproved = \"x=y.png\"\n",
                "only a character",
            ),
            (
                "[[character]]\nname = \"a\"\nonly = [\"D01\"]\nfirst = \"D09\"\n",
                "isn't one of its cells",
            ),
            ("[[scenery]]\nname = \"a\"\nonly = []\n", "names no cells"),
            (
                "[[item]]\nname = \"a\"\nonly = [\"C01\"]\nhat = 1\n",
                "isn't a cast plan",
            ),
        ] {
            std::fs::write(&f, format!("style = \"chalk\"\n{bad}")).unwrap();
            let err = format!("{:#}", Plan::read(&f).unwrap_err());
            assert!(err.contains(says), "{says}: {err}");
        }
    }
}
