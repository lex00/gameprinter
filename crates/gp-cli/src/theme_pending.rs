//! `gp theme pending GAME THEME`: everything of a theme that waits for the
//! owner's verdict, computed from the theme's run folder and its source
//! folder, with nothing written (GitHub issue 240, its first slice;
//! docs/theme-kit.md, "What waits for the owner"). The page at
//! `screen.html?page=pending&look=THEME` draws the same list from
//! `GET api/pending` (crate::mechanic::pending).
//!
//! An item is one picture the owner can judge, a candidate, of:
//!
//! - a pose not approved with candidates whose pictures were not pruned
//!   (`open`), or the same of a pose a character takes his look from
//!   (`look`);
//! - an approved pose with a candidate made after its approval
//!   (`remade`); a pose approved before the time was kept has none;
//! - an element whose record is a prompt's, with no approval (`open`) or
//!   with a candidate made after it (`remade`).
//!
//! Each item has its spoken label (`CELL Rn`, `ID Rn`: a round number is
//! one candidate of its pose or element), its full sha256, when it was
//! made, and its pose's character and colour bank. Items are grouped by
//! character, the elements in a group of their own, and the group with the
//! newest picture comes first.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use gp_mcp::{element, pose};
use serde::Serialize;
use serde_json::json;

use crate::Outcome;

/// Why a pose or an element waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Why {
    /// Not approved, with candidates.
    Open,
    /// The pose a character's other poses take their look from, kept and
    /// not approved.
    Look,
    /// Approved, with a candidate made after the approval.
    Remade,
}

impl Why {
    fn words(self) -> &'static str {
        match self {
            Why::Open => "not approved",
            Why::Look => "his look pose, kept and not approved",
            Why::Remade => "approved, and made again since",
        }
    }
}

/// One picture that waits: a candidate of a pose or of an element.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Item {
    /// What the owner says to name it: `CELL Rn` or `ID Rn`.
    pub label: String,
    pub round: u32,
    pub sha256: String,
    pub made_ms: u64,
    /// The pose's outline score, when it was measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<f64>,
    /// Its picture is in the folder it is read from.
    pub there: bool,
}

/// The approved picture of a pose or an element that waits again.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Approved {
    /// The approved candidate's sha256, when the record names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Its round, when it is still among the candidates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    pub at_ms: u64,
}

/// A pose that waits, with its pictures oldest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Pose {
    pub cell: String,
    pub why: Why,
    pub character: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approved>,
    pub items: Vec<Item>,
}

/// An element that waits, with its pictures oldest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Element {
    pub id: String,
    pub why: Why,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approved>,
    pub items: Vec<Item>,
}

/// One character's poses that wait, or the elements that do.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Group {
    /// `character` or `elements`.
    pub kind: &'static str,
    /// The character's name; empty for poses whose record names none, and
    /// for the elements.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<u8>,
    /// When its newest picture was made.
    pub newest_ms: u64,
    pub poses: Vec<Pose>,
    pub elements: Vec<Element>,
    /// The character's approved poses, by cell: what the page shows beside
    /// the group for him.
    pub approved: Vec<String>,
}

impl Group {
    fn items(&self) -> impl Iterator<Item = &Item> {
        self.poses
            .iter()
            .flat_map(|p| &p.items)
            .chain(self.elements.iter().flat_map(|e| &e.items))
    }

    /// The group's head, as the text and the page say it.
    fn head(&self) -> String {
        match (self.kind, self.name.as_str()) {
            ("elements", _) => "elements".to_owned(),
            (_, "") => "poses of no character".to_owned(),
            (_, n) => match self.bank {
                Some(k) => format!("{n}, bank {k}"),
                None => n.to_owned(),
            },
        }
    }
}

/// What waits for the owner's verdict in one theme.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Pending {
    pub run: PathBuf,
    /// The source folder the elements were read from; none when no games
    /// checkout was found.
    pub src: Option<PathBuf>,
    pub groups: Vec<Group>,
    /// An element record that can't be read, by its words.
    pub unread: Vec<String>,
}

impl Pending {
    fn poses(&self) -> usize {
        self.groups.iter().map(|g| g.poses.len()).sum()
    }

    fn elements(&self) -> usize {
        self.groups.iter().map(|g| g.elements.len()).sum()
    }

    fn pictures(&self, of_poses: bool) -> usize {
        self.groups
            .iter()
            .map(|g| {
                if of_poses {
                    g.poses.iter().map(|p| p.items.len()).sum::<usize>()
                } else {
                    g.elements.iter().map(|e| e.items.len()).sum()
                }
            })
            .sum()
    }

    /// The counts the text's first line and the page's head say.
    pub(crate) fn counts(&self) -> serde_json::Value {
        json!({
            "poses": self.poses(),
            "pose_pictures": self.pictures(true),
            "elements": self.elements(),
            "element_pictures": self.pictures(false),
        })
    }
}

/// The record's cells in the run's `poses` folder, by their files' names.
fn record_cells(run: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_owned))
        .collect();
    out.sort();
    out
}

/// The character a pose's record says it draws: its layers' name, else its
/// record's.
fn character_of(r: &pose::Record) -> String {
    match &r.layers {
        Some(l) if !l.character.is_empty() => l.character.clone(),
        _ => r.character.clone(),
    }
}

/// The list, from the run folder and, for the elements, the theme's source
/// folder. Reads only.
pub(crate) fn list(run: &Path, src: Option<&Path>) -> Pending {
    let layers = gp_mcp::layers::read(run);
    let bank_of = |name: &str| {
        layers
            .as_ref()
            .and_then(|l| l.characters.get(name))
            .and_then(|c| c.bank)
    };
    // The poses a character takes his look from: the layers' word, and the
    // older character files' (`poses/characters`).
    let mut looks: BTreeSet<String> = layers
        .iter()
        .flat_map(|l| l.characters.values())
        .map(|c| c.look.clone())
        .filter(|l| !l.is_empty())
        .collect();
    looks.extend(pose::characters(run).into_iter().filter_map(|c| c.look));

    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut approved_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut waiting: Vec<Pose> = Vec::new();
    for file_cell in record_cells(run) {
        let Some(r) = pose::read(run, &file_cell) else {
            continue;
        };
        let cell = if r.cell.is_empty() {
            file_cell
        } else {
            r.cell.clone()
        };
        let character = character_of(&r);
        let all = pose::candidates(run, &cell);
        let live: Vec<&pose::Candidate> = all.iter().filter(|c| !c.pruned).collect();
        let item = |c: &pose::Candidate| Item {
            label: format!("{cell} R{}", c.round),
            round: c.round,
            sha256: c.sha256.clone(),
            made_ms: c.made_ms,
            outline: c.outline,
            there: pose::picture(run, &cell, &c.sha256).is_file(),
        };
        let (why, items, approved) = if r.approved {
            approved_of
                .entry(character.clone())
                .or_default()
                .push(cell.clone());
            // When it was approved; a pose approved before that was kept
            // has nothing newer.
            let at = match r.approved_ms {
                0 => r.approved_recipe.as_ref().map_or(0, |a| a.approved_ms),
                n => n,
            };
            if at == 0 {
                continue;
            }
            let newer: Vec<Item> = live
                .iter()
                .filter(|c| c.made_ms > at && c.sha256 != r.picked)
                .map(|c| item(c))
                .collect();
            let picked = (!r.picked.is_empty()).then(|| r.picked.clone());
            let round = all.iter().find(|c| c.sha256 == r.picked).map(|c| c.round);
            (
                Why::Remade,
                newer,
                Some(Approved {
                    sha256: picked,
                    round,
                    at_ms: at,
                }),
            )
        } else {
            let why = if looks.contains(&cell) {
                Why::Look
            } else {
                Why::Open
            };
            (why, live.iter().map(|c| item(c)).collect(), None)
        };
        if items.is_empty() {
            continue;
        }
        waiting.push(Pose {
            bank: bank_of(&character),
            cell,
            why,
            character,
            approved,
            items,
        });
    }
    for p in waiting {
        let g = groups.entry(p.character.clone()).or_insert_with(|| Group {
            kind: "character",
            name: p.character.clone(),
            bank: bank_of(&p.character),
            newest_ms: 0,
            poses: Vec::new(),
            elements: Vec::new(),
            approved: Vec::new(),
        });
        g.poses.push(p);
    }
    for g in groups.values_mut() {
        g.approved = approved_of.remove(&g.name).unwrap_or_default();
        g.approved.sort();
    }

    // The elements, each a prompt's record with candidates.
    let mut unread = Vec::new();
    let mut elements = Vec::new();
    if let Some(src) = src.filter(|s| element::dir(s).is_dir()) {
        let (records, bad) = element::read_all(src);
        unread = bad;
        for r in records {
            let element::Source::Prompt(p) = &r.source else {
                continue;
            };
            let cands = element::candidates(src, &r.id);
            let item = |c: &element::Candidate| Item {
                label: format!("{} R{}", r.id, c.round),
                round: c.round,
                sha256: c.sha256.clone(),
                made_ms: c.made_ms,
                outline: None,
                there: element::kept_path(src, &c.sha256).is_file(),
            };
            let (why, items, approved) = match &r.approved {
                None => (Why::Open, cands.iter().map(item).collect::<Vec<_>>(), None),
                Some(a) => {
                    let sha = (p.result.len() == 64
                        && p.result.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| p.result.clone());
                    let newer = cands
                        .iter()
                        .filter(|c| a.at_ms > 0 && c.made_ms > a.at_ms)
                        .filter(|c| Some(&c.sha256) != sha.as_ref())
                        .map(item)
                        .collect();
                    let round = cands
                        .iter()
                        .find(|c| Some(&c.sha256) == sha.as_ref())
                        .map(|c| c.round);
                    (
                        Why::Remade,
                        newer,
                        Some(Approved {
                            sha256: sha,
                            round,
                            at_ms: a.at_ms,
                        }),
                    )
                }
            };
            if !items.is_empty() {
                elements.push(Element {
                    id: r.id.clone(),
                    why,
                    approved,
                    items,
                });
            }
        }
    }

    let mut out: Vec<Group> = groups
        .into_values()
        .filter(|g| !g.poses.is_empty())
        .collect();
    if !elements.is_empty() {
        out.push(Group {
            kind: "elements",
            name: String::new(),
            bank: None,
            newest_ms: 0,
            poses: Vec::new(),
            elements,
            approved: Vec::new(),
        });
    }
    for g in &mut out {
        for p in &mut g.poses {
            p.items.sort_by_key(|i| i.round);
        }
        for e in &mut g.elements {
            e.items.sort_by_key(|i| i.round);
        }
        g.poses.sort_by(|a, b| a.cell.cmp(&b.cell));
        g.elements.sort_by(|a, b| a.id.cmp(&b.id));
        g.newest_ms = g.items().map(|i| i.made_ms).max().unwrap_or(0);
    }
    // The newest group first; groups made at the same time by their names.
    out.sort_by(|a, b| {
        b.newest_ms
            .cmp(&a.newest_ms)
            .then_with(|| a.kind.cmp(b.kind))
            .then_with(|| a.name.cmp(&b.name))
    });
    Pending {
        run: run.to_owned(),
        src: src.map(Path::to_owned),
        groups: out,
        unread,
    }
}

/// `ms` since the epoch as UTC to the minute (2026-12-08 19:24 UTC); 0 is
/// a time no one kept.
fn when(ms: u64) -> String {
    if ms == 0 {
        return "at a time not kept".to_owned();
    }
    let secs = ms / 1000;
    let day = secs % 86_400;
    format!(
        "{} {:02}:{:02} UTC",
        crate::game_new::date_of_days((secs / 86_400) as i64),
        day / 3600,
        day / 60 % 60,
    )
}

/// The list in words: a line of counts, then each group, newest first,
/// with each pose or element and each of its pictures.
pub(crate) fn text(p: &Pending, game: &str, theme: &str) -> String {
    let (poses, elements) = (p.poses(), p.elements());
    if poses + elements == 0 {
        let mut t = format!("nothing of {theme} ({game}) waits for the owner's verdict\n");
        if p.src.is_none() {
            t.push_str("no games checkout was found, so no element was read\n");
        }
        return t;
    }
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let (pp, ep) = (p.pictures(true), p.pictures(false));
    let mut t = format!(
        "{theme} ({game}): {poses} pose{} ({pp} picture{}) and {elements} element{} ({ep} picture{}) wait for the owner's verdict, in {} group{}, the newest first. The page: screen.html?page=pending&look={theme}\n",
        s(poses),
        s(pp),
        s(elements),
        s(ep),
        p.groups.len(),
        s(p.groups.len()),
    );
    let line = |t: &mut String, i: &Item| {
        t.push_str(&format!(
            "    {}  made {}{}  {}{}\n",
            i.label,
            when(i.made_ms),
            i.outline
                .map(|o| format!("  outline {o:.2}"))
                .unwrap_or_default(),
            i.sha256,
            if i.there {
                ""
            } else {
                "  (its picture is not here)"
            },
        ));
    };
    let approved = |a: &Option<Approved>| match a {
        Some(Approved {
            round: Some(r),
            at_ms,
            ..
        }) => format!(" (approved R{r}, {})", when(*at_ms)),
        Some(Approved { at_ms, .. }) => format!(" (approved {})", when(*at_ms)),
        None => String::new(),
    };
    for g in &p.groups {
        t.push_str(&format!("\n{}, newest {}\n", g.head(), when(g.newest_ms)));
        for x in &g.poses {
            t.push_str(&format!(
                "  {}: {}{}\n",
                x.cell,
                x.why.words(),
                approved(&x.approved)
            ));
            for i in &x.items {
                line(&mut t, i);
            }
        }
        for x in &g.elements {
            t.push_str(&format!(
                "  {}: {}{}\n",
                x.id,
                x.why.words(),
                approved(&x.approved)
            ));
            for i in &x.items {
                line(&mut t, i);
            }
        }
    }
    if p.src.is_none() {
        t.push_str("\nno games checkout was found, so no element was read\n");
    }
    for u in &p.unread {
        t.push_str(&format!("an element record that can't be read: {u}\n"));
    }
    t
}

/// The list as JSON: the counts and the groups.
pub(crate) fn to_json(p: &Pending, game: &str, theme: &str) -> serde_json::Value {
    let mut v = serde_json::to_value(p).unwrap_or_default();
    v["game"] = json!(game);
    v["theme"] = json!(theme);
    v["counts"] = p.counts();
    v
}

/// `gp theme pending GAME THEME`.
pub(crate) fn run(
    paths: &gp_evidence::Paths,
    game: &str,
    theme: &str,
    run: Option<&PathBuf>,
    src: Option<&PathBuf>,
) -> Result<Outcome> {
    let run = run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        anyhow::bail!("{} is not there: no run of that theme", run.display());
    }
    let src = crate::theme_pose::src_of(game, theme, src);
    let p = list(&run, src.as_deref());
    Ok(Outcome::ok(to_json(&p, game, theme), text(&p, game, theme)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gp_theme::pix::Rgba;

    /// A candidate of `cell` made at `ms`, its picture a flat square.
    pub(crate) fn made(run: &Path, cell: &str, ms: u64) -> String {
        let d = run.join("made");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(format!("{cell}-{ms}.png"));
        let mut img = Rgba::new(8, 8);
        img.pixels.fill([(ms % 251) as u8, 40, 90, 255]);
        std::fs::write(&f, img.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.9),
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let sha = pose::add_candidate(run, cell, &f, &made).unwrap().sha256;
        set_made_ms(
            &run.join("poses").join(format!("{cell}.candidates.jsonl")),
            &sha,
            ms,
        );
        sha
    }

    /// Sets the `made_ms` of the line of `sha` in a candidates file.
    pub(crate) fn set_made_ms(file: &Path, sha: &str, ms: u64) {
        let text = std::fs::read_to_string(file).unwrap();
        let lines: Vec<String> = text
            .lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
                if v["sha256"] == sha {
                    v["made_ms"] = json!(ms);
                }
                v.to_string()
            })
            .collect();
        std::fs::write(file, lines.join("\n") + "\n").unwrap();
    }

    pub(crate) fn record(run: &Path, cell: &str, who: &str, approved: Option<(&str, u64)>) {
        pose::write(
            run,
            &pose::Record {
                cell: cell.to_owned(),
                picked: approved.map(|a| a.0.to_owned()).unwrap_or_default(),
                approved: approved.is_some(),
                approved_ms: approved.map_or(0, |a| a.1),
                layers: Some(gp_mcp::layers::PoseLayers {
                    character: who.to_owned(),
                    ..Default::default()
                }),
                ..pose::Record::default()
            },
        )
        .unwrap();
    }

    /// A made-up run: a guest with an open pose and an approved one made
    /// again since, a host whose look pose is kept and not approved, an
    /// approved pose with nothing newer, a pose whose only candidate was
    /// pruned, and a source with two prompt elements, one never approved
    /// and one approved and made again, and one approved with nothing
    /// newer.
    pub(crate) fn made_up(d: &Path) -> (PathBuf, PathBuf) {
        let run = pose::run_dir(d, "agame", "alook");
        std::fs::create_dir_all(run.join("prompts/characters")).unwrap();
        std::fs::write(run.join("prompts/theme.toml"), "global = \"\"\n").unwrap();
        std::fs::write(
            run.join("prompts/characters/guest.toml"),
            "name = \"guest\"\nbank = 2\n",
        )
        .unwrap();
        std::fs::write(
            run.join("prompts/characters/host.toml"),
            "name = \"host\"\nlook = \"H01\"\n",
        )
        .unwrap();
        // The guest: Y01 open with two rounds; Y02 approved at 2000 and
        // made again at 3000; Y03 approved with nothing newer; Y04's one
        // candidate pruned.
        record(&run, "Y01", "guest", None);
        made(&run, "Y01", 1500);
        made(&run, "Y01", 2500);
        let y02 = made(&run, "Y02", 1000);
        record(&run, "Y02", "guest", Some((&y02, 2000)));
        made(&run, "Y02", 3000);
        let y03 = made(&run, "Y03", 1000);
        record(&run, "Y03", "guest", Some((&y03, 2000)));
        record(&run, "Y04", "guest", None);
        let y04 = made(&run, "Y04", 1200);
        let f = run.join("poses/Y04.candidates.jsonl");
        let t = std::fs::read_to_string(&f).unwrap().replace(
            &format!("\"sha256\":\"{y04}\""),
            &format!("\"sha256\":\"{y04}\",\"pruned\":true"),
        );
        std::fs::write(&f, t).unwrap();
        // The host: his look pose H01, one round at 4000.
        record(&run, "H01", "host", None);
        made(&run, "H01", 4000);

        let src = d.join("games/agame/themes/alook-src");
        let el = element::dir(&src);
        std::fs::create_dir_all(element::kept(&src)).unwrap();
        let rec = |id: &str, approved: &str| {
            std::fs::write(
                el.join(format!("{id}.toml")),
                format!(
                    "format = \"gp-element 1\"\nid = \"{id}\"\n\n[source]\nkind = \"prompt\"\nmodel = \"gpt_image_2\"\nratio = \"1:1\"\nquality = \"high\"\nprompt = \"A keg.\"\ncall = \"unknown\"\nresult = \"{}\"\n{approved}",
                    "a".repeat(64)
                ),
            )
            .unwrap();
        };
        let line = |id: &str, round: u32, sha: &str, ms: u64| {
            use std::io::Write as _;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(element::candidates_path(&src, id))
                .unwrap();
            writeln!(
                f,
                "{}",
                json!({"sha256": sha, "round": round, "model": "gpt_image_2", "credits": 5,
                    "prompt": "A keg.", "made_ms": ms, "call": "k", "task": "t", "gp": "0"})
            )
            .unwrap();
        };
        rec("sign", "");
        line("sign", 1, &"1".repeat(64), 500);
        rec("keg", "\n[approved]\nat_ms = 2000\n");
        line("keg", 1, &"a".repeat(64), 1000);
        line("keg", 2, &"2".repeat(64), 5000);
        rec("crate", "\n[approved]\nat_ms = 2000\n");
        line("crate", 1, &"a".repeat(64), 1000);
        std::fs::write(element::kept_path(&src, &"2".repeat(64)), b"png").unwrap();
        (run, src)
    }

    fn walk(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut todo = vec![d.to_owned()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push((p.clone(), std::fs::read(&p).unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    /// Each kind of item is listed with its label, sha256, time, character
    /// and bank; the groups are a character each and the elements, the
    /// newest first; an approved pose or element with nothing newer, and a
    /// pose whose candidates were pruned, are left out; nothing is written.
    #[test]
    fn the_list_has_each_kind_of_item_grouped_newest_first() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let before = (walk(&run), walk(&src));
        let p = list(&run, Some(&src));
        assert_eq!((walk(&run), walk(&src)), before, "the list only reads");

        let heads: Vec<(&str, &str, u64)> = p
            .groups
            .iter()
            .map(|g| (g.kind, g.name.as_str(), g.newest_ms))
            .collect();
        assert_eq!(
            heads,
            [
                ("elements", "", 5000),
                ("character", "host", 4000),
                ("character", "guest", 3000),
            ]
        );
        let guest = &p.groups[2];
        assert_eq!(guest.bank, Some(2));
        assert_eq!(guest.approved, ["Y02", "Y03"]);
        let poses: Vec<(&str, Why, Vec<&str>)> = guest
            .poses
            .iter()
            .map(|x| {
                (
                    x.cell.as_str(),
                    x.why,
                    x.items.iter().map(|i| i.label.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            poses,
            [
                ("Y01", Why::Open, vec!["Y01 R1", "Y01 R2"]),
                ("Y02", Why::Remade, vec!["Y02 R2"]),
            ]
        );
        let y02 = &guest.poses[1];
        assert_eq!(y02.approved.as_ref().unwrap().round, Some(1));
        assert_eq!(y02.approved.as_ref().unwrap().at_ms, 2000);
        assert_eq!((y02.bank, y02.character.as_str()), (Some(2), "guest"));
        let i = &guest.poses[0].items[1];
        assert_eq!((i.made_ms, i.sha256.len(), i.there), (2500, 64, true));
        let host = &p.groups[1];
        assert_eq!(
            (host.poses[0].cell.as_str(), host.poses[0].why, host.bank),
            ("H01", Why::Look, None)
        );
        let el = &p.groups[0].elements;
        let els: Vec<(&str, Why, Vec<&str>, bool)> = el
            .iter()
            .map(|e| {
                (
                    e.id.as_str(),
                    e.why,
                    e.items.iter().map(|i| i.label.as_str()).collect(),
                    e.items[0].there,
                )
            })
            .collect();
        assert_eq!(
            els,
            [
                ("keg", Why::Remade, vec!["keg R2"], true),
                ("sign", Why::Open, vec!["sign R1"], false),
            ]
        );
        assert_eq!(el[0].approved.as_ref().unwrap().round, Some(1));

        let v = to_json(&p, "agame", "alook");
        assert_eq!(
            v["counts"],
            json!({"poses": 3, "pose_pictures": 4, "elements": 2, "element_pictures": 2})
        );
        assert_eq!(v["groups"][2]["poses"][0]["why"], "open");
        assert_eq!(v["groups"][1]["poses"][0]["why"], "look");
        let t = text(&p, "agame", "alook");
        assert!(
            t.starts_with("alook (agame): 3 poses (4 pictures) and 2 elements (2 pictures) wait for the owner's verdict, in 3 groups, the newest first."),
            "{t}"
        );
        assert!(
            t.contains("\nguest, bank 2, newest 1970-01-01 00:00 UTC\n"),
            "{t}"
        );
        assert!(
            t.contains(
                "  Y02: approved, and made again since (approved R1, 1970-01-01 00:00 UTC)\n"
            ),
            "{t}"
        );
        assert!(
            t.contains(&format!(
                "    Y01 R2  made 1970-01-01 00:00 UTC  outline 0.90  {}\n",
                i.sha256
            )),
            "{t}"
        );
        assert!(t.contains("    sign R1  made"), "{t}");
        assert!(t.contains("(its picture is not here)"), "{t}");
        assert!(!t.contains("Y03") && !t.contains("Y04"), "{t}");
        assert!(!t.contains("crate"), "{t}");
    }

    /// With every pose approved and nothing newer, and no source folder,
    /// the list is empty and says so; a pose approved before the time was
    /// kept is not taken as made again.
    #[test]
    fn nothing_waits_when_all_is_approved() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        let sha = made(&run, "Y01", 1000);
        record(&run, "Y01", "guest", Some((&sha, 0)));
        made(&run, "Y01", 9000);
        let p = list(&run, None);
        assert!(p.groups.is_empty());
        assert_eq!(
            text(&p, "agame", "alook"),
            "nothing of alook (agame) waits for the owner's verdict\nno games checkout was found, so no element was read\n"
        );
    }
}
