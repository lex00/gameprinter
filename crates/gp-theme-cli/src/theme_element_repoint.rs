//! `gp theme element repoint`: the picture a pose has picked now, named
//! in the element records that name an earlier one
//! (docs/formats/element.md, "A pose approved again"; GitHub issue 128).
//!
//! A record's input `pose:CELL@SHA` pins one picture of a pose by its
//! hash. When the pose is approved again with another picture,
//! `gp theme element check` names the record
//! ([`crate::theme_element`]'s `pose_moved`), and a person then edited the
//! hash in each record by hand. This command does that edit: it reads the
//! pose's pick from the source folder's `pose-run/poses/CELL.toml`, lists
//! each input that names another hash, and with `--write` puts the pick's
//! hash in place of the old one in the record's text. No other byte of
//! the record changes, no picture is built and no script is run: the
//! build and the check stay the commands they were, and this prints them.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_mcp::element::{self, Record, Source, Step};
use serde::Serialize;
use serde_json::json;

use crate::Outcome;
use crate::theme_element::{Folders, from_file, inside, plural, takes_from};

/// What `gp theme element repoint` was asked.
pub(crate) struct Repoint<'a> {
    pub(crate) game: &'a str,
    pub(crate) theme: &'a str,
    /// The records, by id: all when empty.
    pub(crate) ids: &'a [String],
    pub(crate) write: bool,
    /// `--src` and `--theme-dir` as given, for the commands printed.
    pub(crate) src: Option<&'a Path>,
    pub(crate) theme_dir: Option<&'a Path>,
}

/// One input that names an earlier pick of its pose.
#[derive(Debug, Clone, Serialize)]
struct Moved {
    /// `input NAME` or `step N's input NAME`.
    input: String,
    cell: String,
    /// The hash the record names.
    names: String,
    /// The hash of the pose's pick.
    pick: String,
}

/// A record with such inputs, and its text with them changed (None when
/// the text can't be changed in place).
struct Listed {
    id: String,
    path: PathBuf,
    moved: Vec<Moved>,
    text: Option<String>,
}

/// The `from` of each input a build reads a file by: a derived source's
/// inputs, then each script step's, in the record's order.
fn froms_mut(r: &mut Record) -> Vec<&mut String> {
    let mut out = Vec::new();
    if let Source::Derived(d) = &mut r.source {
        out.extend(d.inputs.iter_mut().map(|i| &mut i.from));
    }
    for s in &mut r.steps {
        if let Step::Script { inputs, .. } = s {
            out.extend(inputs.iter_mut().map(|i| &mut i.from));
        }
    }
    out
}

/// Those inputs in that order, each with what it is in words.
fn inputs(r: &Record) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    if let Source::Derived(d) = &r.source {
        out.extend(
            d.inputs
                .iter()
                .map(|i| (format!("input {}", i.name), i.from.as_str())),
        );
    }
    for (at, s) in r.steps.iter().enumerate() {
        if let Step::Script { inputs, .. } = s {
            out.extend(inputs.iter().map(|i| {
                (
                    format!("step {}'s input {}", at + 1, i.name),
                    i.from.as_str(),
                )
            }));
        }
    }
    out
}

/// A record's text with each input's `from` that is a `was` of `moves`
/// made its `now`, and no other byte changed. The text is searched for
/// each `was`, and a place is changed only when the text then reads as
/// the same record but for one such input: so the same words in a
/// comment, a note or a prompt's reference stay as they are. An error
/// when the text is no record, or when not every such input could be
/// changed this way.
pub(crate) fn repoint_text(text: &str, moves: &[(String, String)]) -> Result<String, String> {
    let mut read = element::from_text(text)?;
    let mut want = read.clone();
    for from in froms_mut(&mut want) {
        if let Some((_, now)) = moves.iter().find(|(was, _)| was == from) {
            from.clone_from(now);
        }
    }
    let wanted: Vec<String> = froms_mut(&mut want.clone())
        .into_iter()
        .map(|f| f.clone())
        .collect();
    // Whether `r` is `want` but for its inputs' `from`s.
    let only_inputs_differ = |r: &Record| {
        let mut r = r.clone();
        let froms = froms_mut(&mut r);
        if froms.len() != wanted.len() {
            return false;
        }
        for (f, w) in froms.into_iter().zip(&wanted) {
            f.clone_from(w);
        }
        r == want
    };
    let mut out = text.to_owned();
    for (was, now) in moves {
        if was.is_empty() || was == now {
            continue;
        }
        let mut at = 0;
        while let Some(i) = out[at..].find(was.as_str()).map(|i| i + at) {
            let end = i + was.len();
            // A longer hash that starts with this one is another picture.
            let whole = !out[end..].starts_with(|c: char| c.is_ascii_alphanumeric());
            let mut tried = out.clone();
            tried.replace_range(i..end, now);
            match element::from_text(&tried) {
                Ok(r) if whole && r != read && only_inputs_differ(&r) => {
                    out = tried;
                    read = r;
                    at = i + now.len();
                }
                _ => at = end,
            }
        }
    }
    if read == want {
        Ok(out)
    } else {
        Err("its text does not name every such input as plain words that can be changed in place: edit the record by hand".to_owned())
    }
}

/// A word of a command line, in single quotes when a shell would read it
/// as more than itself.
fn word(s: &str) -> String {
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./=:@%+,".contains(c));
    if plain {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// `changed` and every record that takes a picture from one of them
/// (`element:ID#FILE`), through however many records: the changed ones
/// first, in their order, then the others by id.
fn with_takers(records: &[Record], changed: &[String]) -> Vec<String> {
    let mut all: BTreeSet<&str> = changed.iter().map(String::as_str).collect();
    loop {
        let more: Vec<&str> = records
            .iter()
            .filter(|r| !all.contains(r.id.as_str()))
            .filter(|r| takes_from(r).iter().any(|id| all.contains(id)))
            .map(|r| r.id.as_str())
            .collect();
        if more.is_empty() {
            break;
        }
        all.extend(more);
    }
    let mut out = changed.to_vec();
    out.extend(
        all.into_iter()
            .filter(|id| !changed.iter().any(|c| c == id))
            .map(str::to_owned),
    );
    out
}

/// `gp theme element repoint`: each input `pose:CELL@SHA` of the records
/// asked for whose pose has another approved pick, listed, and with
/// `write` changed in the record's file.
pub(crate) fn repoint(f: &Folders, a: &Repoint) -> Result<Outcome> {
    let (records, unread) = element::read_all(&f.src);
    let mut chosen: Vec<&Record> = Vec::new();
    for id in a.ids {
        match records.iter().find(|r| &r.id == id) {
            Some(r) if !chosen.iter().any(|c| c.id == r.id) => chosen.push(r),
            Some(_) => {}
            None => bail!(
                "no element {id}: {} is not there, or can't be read",
                element::record_path(&f.src, id).display()
            ),
        }
    }
    let mut refused: Vec<String> = Vec::new();
    if a.ids.is_empty() {
        chosen = records.iter().collect();
        refused.extend(unread.iter().map(|u| format!("can't be read: {u}")));
    }
    let run = gp_mcp::pose::source_run(&f.src);
    let (mut at_pick, mut listed) = (0usize, Vec::<Listed>::new());
    for r in &chosen {
        let mut moved = Vec::new();
        for (what, from) in inputs(r) {
            let Some((cell, sha)) = from.strip_prefix("pose:").and_then(|x| x.split_once('@'))
            else {
                continue;
            };
            let here = format!("{}: {what} ({from})", r.id);
            let pose = inside(cell)
                .then(|| gp_mcp::pose::read(&run, cell))
                .flatten();
            match pose {
                None => refused.push(format!(
                    "{here}: pose {cell} has no record in {}, so it has no approved pick",
                    run.join("poses").display()
                )),
                Some(p) if p.picked.is_empty() => refused.push(format!(
                    "{here}: pose {cell} has no approved pick: it has picked no picture"
                )),
                Some(p) if !p.approved => refused.push(format!(
                    "{here}: pose {cell} has no approved pick: it is not approved now, and its last pick was {}",
                    p.picked
                )),
                Some(p) if p.picked == sha => at_pick += 1,
                Some(p) => match from_file(f, &format!("pose:{cell}@{}", p.picked)) {
                    Ok(_) => moved.push(Moved {
                        input: what,
                        cell: cell.to_owned(),
                        names: sha.to_owned(),
                        pick: p.picked,
                    }),
                    Err(e) => refused.push(format!(
                        "{here}: pose {cell}'s pick is not a picture a build can read: {e}"
                    )),
                },
            }
        }
        if moved.is_empty() {
            continue;
        }
        let path = element::record_path(&f.src, &r.id);
        let moves: Vec<(String, String)> = moved
            .iter()
            .map(|m| {
                (
                    format!("pose:{}@{}", m.cell, m.names),
                    format!("pose:{}@{}", m.cell, m.pick),
                )
            })
            .collect();
        let text = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| repoint_text(&t, &moves));
        if let Err(e) = &text {
            refused.push(format!("{}: {}: {e}", r.id, path.display()));
        }
        listed.push(Listed {
            id: r.id.clone(),
            path,
            moved,
            text: text.ok(),
        });
    }

    let mut text = String::new();
    for l in &listed {
        for m in &l.moved {
            text.push_str(&format!(
                "{}: {} names an earlier picture of pose {}\n    the record names  {}\n    the pose's pick is {}\n",
                l.id, m.input, m.cell, m.names, m.pick
            ));
        }
    }
    for r in &refused {
        text.push_str(&format!("refused: {r}\n"));
    }
    let inputs_moved: usize = listed.iter().map(|l| l.moved.len()).sum();
    let mut sum = format!(
        "{} of {} name an earlier pick; {} at their pose's pick",
        plural(inputs_moved, "input", "inputs"),
        plural(listed.len(), "record", "records"),
        at_pick
    );
    let written = a.write && refused.is_empty() && !listed.is_empty();
    let mut next: Vec<String> = Vec::new();
    let mut build_ids: Vec<String> = Vec::new();
    if !refused.is_empty() {
        sum.push_str(&format!(
            "; {} refused; nothing was written\n",
            refused.len()
        ));
    } else if listed.is_empty() {
        sum.push_str("; nothing to write\n");
    } else if !a.write {
        sum.push_str("; nothing was written: give --write\n");
    } else {
        // Every record's new text is there before one file is touched:
        // a record with none is refused, never written empty.
        let mut ready = Vec::new();
        for l in &listed {
            let Some(new) = l.text.as_deref().filter(|t| !t.is_empty()) else {
                anyhow::bail!(
                    "{}: refused: no new text was made for the record {}, so nothing was written for any record",
                    l.id,
                    l.path.display()
                );
            };
            ready.push((l, new));
        }
        // Each is written whole beside its file and renamed onto it, so a
        // write that stops half way leaves the record as it was.
        let mut made = Vec::new();
        for (l, new) in &ready {
            let dir = l.path.parent().unwrap_or(Path::new("."));
            let mut tmp = tempfile::Builder::new()
                .prefix(".repoint.")
                .suffix(".part")
                .tempfile_in(dir)
                .with_context(|| format!("writing beside {}", l.path.display()))?;
            std::io::Write::write_all(&mut tmp, new.as_bytes())
                .with_context(|| format!("writing beside {}", l.path.display()))?;
            made.push((*l, tmp));
        }
        for (l, tmp) in made {
            tmp.persist(&l.path)
                .with_context(|| format!("writing {}", l.path.display()))?;
            text.push_str(&format!("{}: record written, {}\n", l.id, l.path.display()));
        }
        sum.push_str("; written\n");
        let changed: Vec<String> = listed.iter().map(|l| l.id.clone()).collect();
        build_ids = with_takers(&records, &changed);
        let scripts = records.iter().any(|r| {
            build_ids.contains(&r.id) && r.steps.iter().any(|s| matches!(s, Step::Script { .. }))
        });
        let mut common = vec![word(a.game), word(a.theme)];
        if let Some(d) = a.src {
            common.push(format!("--src {}", word(&d.to_string_lossy())));
        }
        if let Some(d) = a.theme_dir {
            common.push(format!("--theme-dir {}", word(&d.to_string_lossy())));
        }
        if scripts {
            common.push("--run-scripts".to_owned());
        }
        let common = common.join(" ");
        next.push(format!(
            "gp theme element build {common} --write {}",
            build_ids
                .iter()
                .map(|i| word(i))
                .collect::<Vec<_>>()
                .join(" ")
        ));
        next.push(format!("gp theme element check {common}"));
    }
    text.push_str(&sum);
    if !next.is_empty() {
        text.push_str(
            "No picture was built: the theme's files and the records' other hashes are as they were. Next:\n",
        );
        for n in &next {
            text.push_str(&format!("  {n}\n"));
        }
        let takers = &build_ids[listed.len()..];
        if !takers.is_empty() {
            text.push_str(&format!(
                "The build names {} too: {} a picture from a record changed here.\n",
                takers.join(", "),
                if takers.len() == 1 {
                    "it takes"
                } else {
                    "they take"
                }
            ));
        }
        if next[0].contains(" --run-scripts ") {
            text.push_str(
                "A record among them has a script step, which is run only with --run-scripts and, from a tool, on the person's yes.\n",
            );
        }
    }
    // What --write changes of files that are there, for the card that
    // asks the person (gp_mcp::run::plan_of): nothing when one is refused.
    let replaces: Vec<serde_json::Value> = listed
        .iter()
        .filter(|_| refused.is_empty())
        .flat_map(|l| {
            l.moved.iter().map(|m| {
                json!({
                    "file": l.path,
                    "says": format!(
                        "elements/{}.toml: {} names pose {}'s picture {} and would name its pick, {}",
                        l.id, m.input, m.cell, m.names, m.pick
                    ),
                })
            })
        })
        .collect();
    let mut o = Outcome::ok(
        json!({
            "src": f.src,
            "replaces": replaces,
            "records": listed.iter().map(|l| json!({
                "id": l.id,
                "path": l.path,
                "inputs": l.moved,
                "written": written,
            })).collect::<Vec<_>>(),
            "at_pick": at_pick,
            "refused": refused,
            "written": written,
            "build": build_ids,
            "next": next,
        }),
        text,
    );
    o.exit = u8::from(!refused.is_empty());
    Ok(o)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const OLD: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const NEW: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    /// A source folder with nothing in it, and the folders that name it.
    fn made_up(d: &Path) -> Folders {
        let src = d.join("src");
        fs::create_dir_all(element::dir(&src)).unwrap();
        Folders {
            theme: d.join("theme"),
            src,
        }
    }

    /// The pose's record in the source folder, and a file for the picture
    /// it picked.
    fn pose(f: &Folders, cell: &str, picked: &str, approved: bool) {
        let run = gp_mcp::pose::source_run(&f.src);
        gp_mcp::pose::write(
            &run,
            &gp_mcp::pose::Record {
                cell: cell.to_owned(),
                picked: picked.to_owned(),
                approved,
                ..gp_mcp::pose::Record::default()
            },
        )
        .unwrap();
        if !picked.is_empty() {
            let p = run.join("poses").join(cell).join(format!("{picked}.png"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"a picture").unwrap();
        }
    }

    fn flip(name: &str) -> Step {
        Step::Flip {
            on: String::new(),
            name: name.to_owned(),
            across: element::Across::X,
        }
    }

    fn script(inputs: &[(&str, &str)]) -> Step {
        Step::Script {
            run: vec!["/bin/sh".into(), "scripts/stamp.sh".into()],
            script_sha256: element::UNKNOWN.into(),
            timeout_s: None,
            env: BTreeMap::new(),
            inputs: inputs
                .iter()
                .map(|(name, from)| element::ScriptInput {
                    name: (*name).to_owned(),
                    from: (*from).to_owned(),
                    sha256: OLD.to_owned(),
                })
                .collect(),
            outputs: vec![element::ScriptOutput {
                name: "made".into(),
                file: "made.png".into(),
            }],
        }
    }

    /// A derived record of `inputs` (name, from) and `steps`, with one
    /// output.
    fn record(id: &str, inputs: &[(&str, &str)], steps: Vec<Step>) -> Record {
        let last = match steps.last() {
            Some(Step::Flip { name, .. }) => name.clone(),
            _ => "made".to_owned(),
        };
        Record {
            id: id.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Derived(element::Derived {
                inputs: inputs
                    .iter()
                    .map(|(name, from)| element::Input {
                        name: (*name).to_owned(),
                        sha256: OLD.to_owned(),
                        from: (*from).to_owned(),
                    })
                    .collect(),
            }),
            steps,
            outputs: vec![element::Output {
                file: format!("art/{id}.png"),
                from: last,
                size: [1, 1],
                sha256: ZEROS.to_owned(),
                feeds: vec!["pic frame-5-0.png".to_owned()],
            }],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        }
    }

    fn put(f: &Folders, r: &Record) -> String {
        let text = element::to_text(r).unwrap();
        fs::write(element::record_path(&f.src, &r.id), &text).unwrap();
        text
    }

    /// Every file under the source folder, with its bytes.
    fn files(f: &Folders) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(d: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for e in fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.insert(p.clone(), fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&f.src, &mut out);
        out
    }

    fn go(f: &Folders, ids: &[&str], write: bool) -> Outcome {
        let ids: Vec<String> = ids.iter().map(|i| (*i).to_owned()).collect();
        repoint(
            f,
            &Repoint {
                game: "mosshop",
                theme: "hilltop",
                ids: &ids,
                write,
                src: None,
                theme_dir: None,
            },
        )
        .unwrap()
    }

    fn at(cell: &str, sha: &str) -> String {
        format!("pose:{cell}@{sha}")
    }

    /// A record whose input names an earlier pick of its pose is listed
    /// with both hashes, one at the pick is counted and not listed, and
    /// without --write no file of the source folder changes.
    #[test]
    fn a_record_at_an_earlier_pick_is_listed_and_nothing_is_written_without_write() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        pose(&f, "R01", OLD, true);
        pose(&f, "R01", NEW, true);
        pose(&f, "R02", OLD, true);
        put(
            &f,
            &record("badge", &[("pick", &at("R01", OLD))], vec![flip("flipped")]),
        );
        put(
            &f,
            &record("crest", &[("pick", &at("R02", OLD))], vec![flip("flipped")]),
        );
        put(
            &f,
            &record("rug", &[("base", "theme:art/base.png")], vec![flip("f")]),
        );
        let before = files(&f);
        let o = go(&f, &[], false);
        assert_eq!(o.exit, 0);
        assert_eq!(
            o.text,
            format!(
                "badge: input pick names an earlier picture of pose R01\n    the record names  {OLD}\n    the pose's pick is {NEW}\n1 input of 1 record name an earlier pick; 1 at their pose's pick; nothing was written: give --write\n"
            )
        );
        assert_eq!(o.json["written"], false);
        assert_eq!(o.json["records"][0]["id"], "badge");
        assert_eq!(o.json["records"][0]["inputs"][0]["names"], OLD);
        assert_eq!(o.json["records"][0]["inputs"][0]["pick"], NEW);
        assert_eq!(o.json["next"], json!([]));
        // The plan the person's card shows.
        assert_eq!(
            o.json["replaces"],
            json!([{
                "file": element::record_path(&f.src, "badge"),
                "says": format!(
                    "elements/badge.toml: input pick names pose R01's picture {OLD} and would name its pick, {NEW}"
                ),
            }])
        );
        assert_eq!(files(&f), before);
        // Asked for the record at the pick alone: nothing to list.
        let o = go(&f, &["crest"], false);
        assert_eq!(
            o.text,
            "0 inputs of 0 records name an earlier pick; 1 at their pose's pick; nothing to write\n"
        );
        // And with --write there, nothing is written either.
        let o = go(&f, &["crest"], true);
        assert_eq!((o.exit, &o.json["written"]), (0, &json!(false)));
        assert_eq!(files(&f), before);
        // An id with no record is an error, as build's is.
        let none = repoint(
            &f,
            &Repoint {
                game: "mosshop",
                theme: "hilltop",
                ids: &["nothing".to_owned()],
                write: false,
                src: None,
                theme_dir: None,
            },
        );
        assert!(none.is_err());
    }

    /// --write changes the hash in the input's `from` and no other byte
    /// of a record written by hand: its comments, its spacing, a comment
    /// and a note that name the old picture, and the input's `sha256`
    /// stay. A record at the pick keeps its bytes. The commands to run
    /// next are printed, and a second run finds nothing.
    #[test]
    fn write_changes_only_the_hash_and_prints_the_commands_to_run_next() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        pose(&f, "R01", OLD, true);
        pose(&f, "R01", NEW, true);
        pose(&f, "R02", OLD, true);
        let hand = format!(
            "# The badge, cut from the hero's picture.\nformat = \"{}\"\nid = \"badge\"\nnote = \"Made from pose:R01@{OLD} (R01@111111111111), flipped.\"\n\n[source]\nkind = \"derived\"\n\n  # was pose:R01@{OLD} on the first build\n  [[source.input]]\n  name   = \"pick\"\n  sha256 = \"{OLD}\"\n  from   = 'pose:R01@{OLD}'   # the pick\n\n[[step]]\nop = \"flip\"\nas = \"flipped\"\nacross = \"x\"\n\n[[output]]\nfile = \"art/badge.png\"\nfrom = \"flipped\"\nsize = [1, 1]\nsha256 = \"{ZEROS}\"\nfeeds = [\"pic frame-5-0.png\"]",
            element::FORMAT
        );
        let badge = element::record_path(&f.src, "badge");
        fs::write(&badge, &hand).unwrap();
        let was = element::read(&f.src, "badge").unwrap();
        assert_eq!(element::problems(&was), Vec::<String>::new());
        let crest = put(
            &f,
            &record("crest", &[("pick", &at("R02", OLD))], vec![flip("flipped")]),
        );
        let before = files(&f);
        let o = go(&f, &[], true);
        assert_eq!(o.exit, 0, "{}", o.text);
        let after = files(&f);
        let changed: Vec<&PathBuf> = after
            .iter()
            .filter(|(p, b)| before.get(*p) != Some(b))
            .map(|(p, _)| p)
            .collect();
        assert_eq!(changed, [&badge]);
        assert_eq!(after.len(), before.len());
        let now = fs::read_to_string(&badge).unwrap();
        let line = format!("  from   = 'pose:R01@{OLD}'   # the pick\n");
        assert_eq!(hand.matches(&line).count(), 1);
        assert_eq!(
            now,
            hand.replace(
                &line,
                &format!("  from   = 'pose:R01@{NEW}'   # the pick\n")
            )
        );
        assert_eq!(
            fs::read_to_string(element::record_path(&f.src, "crest")).unwrap(),
            crest
        );
        // The record reads as it did but for that input's from.
        let mut want = was;
        let Source::Derived(dv) = &mut want.source else {
            panic!()
        };
        dv.inputs[0].from = at("R01", NEW);
        assert_eq!(element::read(&f.src, "badge").unwrap(), want);
        assert_eq!(
            o.text,
            format!(
                "badge: input pick names an earlier picture of pose R01\n    the record names  {OLD}\n    the pose's pick is {NEW}\nbadge: record written, {}\n1 input of 1 record name an earlier pick; 1 at their pose's pick; written\nNo picture was built: the theme's files and the records' other hashes are as they were. Next:\n  gp theme element build mosshop hilltop --write badge\n  gp theme element check mosshop hilltop\n",
                badge.display()
            )
        );
        assert_eq!(o.json["written"], true);
        assert_eq!(o.json["build"], json!(["badge"]));
        // Again: both are at their poses' picks.
        let o = go(&f, &[], true);
        assert_eq!(
            o.text,
            "0 inputs of 0 records name an earlier pick; 2 at their pose's pick; nothing to write\n"
        );
        assert_eq!(files(&f), after);
    }

    /// Two inputs of one record, a derived source's and a script step's,
    /// of two poses, are both changed, and a third at its pose's pick is
    /// not. The build command has --run-scripts for the script step, and
    /// names the record that takes a picture from the changed one, with
    /// the folders the command was given.
    #[test]
    fn two_inputs_of_one_record_are_both_changed_and_the_build_names_its_takers() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let third = "3".repeat(64);
        pose(&f, "R01", NEW, true);
        pose(&f, "R02", &third, true);
        pose(&f, "R03", OLD, true);
        let seal = record(
            "seal",
            &[("pick", &at("R01", OLD)), ("still", &at("R03", OLD))],
            vec![
                script(&[
                    ("other.png", &at("R02", OLD)),
                    ("same.png", &at("R01", OLD)),
                ]),
                flip("sealed"),
            ],
        );
        let text = put(&f, &seal);
        put(
            &f,
            &record(
                "frame",
                &[("seal", "element:seal#art/seal.png")],
                vec![flip("f")],
            ),
        );
        put(
            &f,
            &record("rug", &[("base", "theme:art/base.png")], vec![flip("f")]),
        );
        let ids = ["seal".to_owned()];
        let o = repoint(
            &f,
            &Repoint {
                game: "mosshop",
                theme: "hilltop",
                ids: &ids,
                write: true,
                src: Some(Path::new("the src")),
                theme_dir: Some(Path::new("t/theme")),
            },
        )
        .unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let moved: Vec<(String, String, String)> = o.json["records"][0]["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let s = |k: &str| m[k].as_str().unwrap().to_owned();
                (s("input"), s("cell"), s("pick"))
            })
            .collect();
        assert_eq!(
            moved,
            [
                ("input pick".to_owned(), "R01".to_owned(), NEW.to_owned()),
                (
                    "step 1's input other.png".to_owned(),
                    "R02".to_owned(),
                    third.clone()
                ),
                (
                    "step 1's input same.png".to_owned(),
                    "R01".to_owned(),
                    NEW.to_owned()
                ),
            ]
        );
        assert_eq!(o.json["at_pick"], 1);
        let now = fs::read_to_string(element::record_path(&f.src, "seal")).unwrap();
        assert_eq!(
            now,
            text.replace(&at("R01", OLD), &at("R01", NEW))
                .replace(&at("R02", OLD), &at("R02", &third))
        );
        assert_eq!(now.matches(&at("R03", OLD)).count(), 1);
        // The inputs' own hashes are the last build's still.
        assert_eq!(now.matches(&format!("sha256 = \"{OLD}\"")).count(), 4);
        assert_eq!(
            o.json["next"],
            json!([
                "gp theme element build mosshop hilltop --src 'the src' --theme-dir t/theme --run-scripts --write seal frame",
                "gp theme element check mosshop hilltop --src 'the src' --theme-dir t/theme --run-scripts",
            ])
        );
        assert!(
            o.text.contains(
                "The build names frame too: it takes a picture from a record changed here.\n"
            ),
            "{}",
            o.text
        );
        assert!(o.text.contains("on the person's yes"), "{}", o.text);
    }

    /// An input whose pose has no approved pick is refused: no record of
    /// the pose, a pose that picked nothing, one not approved now, and a
    /// pick whose picture the source folder does not keep. Each is named,
    /// the exit is 1, and --write then writes nothing, not even the
    /// record that could be changed. A record that can't be read is
    /// refused when all are asked for.
    #[test]
    fn a_pose_with_no_approved_pick_is_refused_and_nothing_is_written() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        pose(&f, "R01", NEW, true);
        pose(&f, "R03", "", true);
        pose(&f, "R04", NEW, false);
        pose(&f, "R05", NEW, true);
        fs::remove_file(f.src.join(format!("pose-run/poses/R05/{NEW}.png"))).unwrap();
        for (id, cell) in [
            ("a-fine", "R01"),
            ("b-none", "R02"),
            ("c-unpicked", "R03"),
            ("d-open", "R04"),
            ("e-gone", "R05"),
        ] {
            put(
                &f,
                &record(id, &[("pick", &at(cell, OLD))], vec![flip("flipped")]),
            );
        }
        let before = files(&f);
        for write in [false, true] {
            let o = go(&f, &[], write);
            assert_eq!(o.exit, 1);
            assert_eq!(o.json["written"], false);
            assert_eq!(o.json["replaces"], json!([]));
            let refused: Vec<&str> = o.json["refused"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|r| r.as_str())
                .collect();
            assert_eq!(refused.len(), 4, "{refused:?}");
            assert!(
                refused[0].starts_with(&format!(
                    "b-none: input pick (pose:R02@{OLD}): pose R02 has no record in "
                )) && refused[0].ends_with(", so it has no approved pick"),
                "{}",
                refused[0]
            );
            assert_eq!(
                refused[1],
                format!(
                    "c-unpicked: input pick (pose:R03@{OLD}): pose R03 has no approved pick: it has picked no picture"
                )
            );
            assert_eq!(
                refused[2],
                format!(
                    "d-open: input pick (pose:R04@{OLD}): pose R04 has no approved pick: it is not approved now, and its last pick was {NEW}"
                )
            );
            assert!(
                refused[3].starts_with(&format!(
                    "e-gone: input pick (pose:R05@{OLD}): pose R05's pick is not a picture a build can read: pose:R05@{NEW}: "
                )) && refused[3].contains(&format!("keeps no picture {NEW}.png of that pose")),
                "{}",
                refused[3]
            );
            assert!(
                o.text.contains("a-fine: input pick names an earlier picture of pose R01\n")
                    && o.text.ends_with(
                        "1 input of 1 record name an earlier pick; 0 at their pose's pick; 4 refused; nothing was written\n"
                    ),
                "{}",
                o.text
            );
            assert_eq!(files(&f), before);
        }
        // The one that can be changed, asked for by name, is written.
        let o = go(&f, &["a-fine"], true);
        assert_eq!((o.exit, &o.json["written"]), (0, &json!(true)));
        // A file that is no record: refused when all are asked for.
        for id in ["b-none", "c-unpicked", "d-open", "e-gone"] {
            fs::remove_file(element::record_path(&f.src, id)).unwrap();
        }
        fs::write(element::record_path(&f.src, "torn"), "id = ").unwrap();
        let o = go(&f, &[], true);
        assert_eq!(o.exit, 1);
        assert!(o.text.starts_with("refused: can't be read: "), "{}", o.text);
        assert_eq!(go(&f, &["a-fine"], true).exit, 0);
    }

    /// The text is changed where an input names the picture and nowhere
    /// else: a prompt record's reference with the same words is what a
    /// call sent and stays, a longer hash that starts with the old one is
    /// another picture, and an input written as an inline table is
    /// changed in place. A text whose input can't be found as plain
    /// words is refused.
    #[test]
    fn the_text_changes_only_where_an_input_names_the_picture() {
        let (old, new) = (at("R01", OLD), at("R01", NEW));
        let moves = [(old.clone(), new.clone())];
        // A prompt record with a reference and a script step's input.
        let mut r = record("lamp", &[], vec![script(&[("pick.png", &old)])]);
        r.source = Source::Prompt(element::Prompt {
            model_version: String::new(),
            seed: None,
            model: "a-model".into(),
            ratio: "1:1".into(),
            quality: "high".into(),
            prompt: "A lamp.".into(),
            call: "key".into(),
            result: ZEROS.into(),
            own: BTreeMap::new(),
            layers: Vec::new(),
            references: vec![element::Reference {
                tag: "look".into(),
                sha256: OLD.into(),
                from: old.clone(),
                source_sha256: String::new(),
            }],
            nudge: None,
        });
        let text = element::to_text(&r).unwrap();
        assert_eq!(text.matches(&old).count(), 2);
        let out = repoint_text(&text, &moves).unwrap();
        let mut want = r.clone();
        let Step::Script { inputs, .. } = &mut want.steps[0] else {
            panic!()
        };
        inputs[0].from.clone_from(&new);
        assert_eq!(element::from_text(&out).unwrap(), want);
        assert_eq!(out, element::to_text(&want).unwrap());
        assert_eq!(
            (out.matches(&old).count(), out.matches(&new).count()),
            (1, 1)
        );

        // A short hash in the record, and a longer one that starts with it.
        let short = at("R01", "1111");
        let r = record(
            "badge",
            &[("a", &old), ("b", &short)],
            vec![flip("flipped")],
        );
        let text = element::to_text(&r).unwrap();
        let out = repoint_text(&text, &[(short.clone(), new.clone())]).unwrap();
        assert_eq!(
            out,
            text.replace(&format!("{short}\""), &format!("{new}\""))
        );
        assert_eq!(out.matches(&old).count(), 1);

        // An inline table.
        let table = format!(
            "[source]\nkind = \"derived\"\n\n[[source.input]]\nname = \"a\"\nsha256 = \"{OLD}\"\nfrom = \"{old}\"\n\n[[source.input]]\nname = \"b\"\nsha256 = \"{OLD}\"\nfrom = \"{short}\"\n"
        );
        assert_eq!(text.matches(&table).count(), 1);
        let inline = format!(
            "[source]\nkind = \"derived\"\ninput = [ {{ name = \"a\", sha256 = \"{OLD}\", from = \"{old}\" }}, {{ from = \"{short}\", name = \"b\", sha256 = \"{OLD}\" }} ]\n"
        );
        let text = text.replace(&table, &inline);
        assert_eq!(element::from_text(&text).unwrap(), r);
        let out = repoint_text(&text, &moves).unwrap();
        assert_eq!(out, text.replace(&format!("{old}\""), &format!("{new}\"")));

        // Nothing to change: the same bytes.
        assert_eq!(repoint_text(&text, &[]).unwrap(), text);
        // The input's words written with an escape: not found, refused.
        let escaped = text.replace(&format!("\"{old}\""), &format!("\"pose\\u003AR01@{OLD}\""));
        assert_eq!(element::from_text(&escaped).unwrap(), r);
        let e = repoint_text(&escaped, &moves).unwrap_err();
        assert!(e.contains("edit the record by hand"), "{e}");
        // No record at all.
        assert!(repoint_text("id = ", &moves).is_err());
    }
}
