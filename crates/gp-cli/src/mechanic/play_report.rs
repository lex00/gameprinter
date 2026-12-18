//! A report from play (GitHub issue 211; docs/mechanic-page.md, "Point
//! and tell"): the person pauses the screen page, points at what is wrong
//! and says so. The page asks the model's frame what is under the box
//! (preview.js's `under`: each body's kind and picture, and a large-art
//! theme's art file drawn there) and posts it with the words to
//! `POST api/report`. The report is the person's own words and what they
//! pointed at, so it goes in the games repo (decision 8 of epic #170):
//!
//! | Where | When |
//! |---|---|
//! | `GAME/themes/THEME-src/reports/NNN.toml` | The pictures shown were a theme's, and the theme is in the checkout |
//! | `GAME/reports/NNN.toml` | Any other |
//!
//! It names the asset under the pointer (the topmost thing: its kind, its
//! picture, the theme's art file and, when an actor record of the theme
//! names one of those, the actor), so no agent guesses which picture the
//! words are about. A quest-log row in the home names the same asset and
//! the report, and links to the frame: a clip of the play up to it (the
//! row's `clip` and `frames`), the clip shown when the person pointed at
//! one, or the model's own presses from its start kept under the home.
//! The report stays `open` until someone closes it; the Played stage
//! counts the open ones.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};

use super::session::name_ok;

/// The first line of a report file.
pub(crate) const FORMAT: &str = "gp-report 1";

/// The quick choices beside the words, as the editor's point-and-tell has
/// them (editor/src/point.ts's CHOICES).
pub(crate) const CHOICES: [&str; 5] = ["missing", "position", "look", "sound", "react"];

/// The folder a report goes to: the theme's records when the pictures
/// were a theme's of this checkout, else the game's.
pub(crate) fn reports_dir(game_dir: &Path, theme: Option<&str>) -> PathBuf {
    match theme.filter(|t| name_ok(t) && game_dir.join("themes").join(t).is_dir()) {
        Some(t) => game_dir
            .join("themes")
            .join(format!("{t}-src"))
            .join("reports"),
        None => game_dir.join("reports"),
    }
}

/// The theme a report is about: the pictures shown, unless they were the
/// game's own.
pub(crate) fn theme_of(pictures: Option<&str>) -> Option<&str> {
    pictures.filter(|p| !p.is_empty() && *p != "game" && *p != "original")
}

/// The actor of a theme an actor record names for a thing under the
/// pointer: a file under `THEME-src/actors/` whose text names the thing's
/// kind, picture or art file in quotes. Until the theme's actor records
/// (GitHub issue 169) have a reader of their own this is the plainest
/// test, and a theme with none names no actor.
pub(crate) fn actor_for(game_dir: &Path, theme: Option<&str>, thing: &Value) -> Option<String> {
    let t = theme.filter(|t| name_ok(t))?;
    let dir = game_dir
        .join("themes")
        .join(format!("{t}-src"))
        .join("actors");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let names: Vec<String> = ["kind", "picture", "art"]
        .iter()
        .filter_map(|k| thing[*k].as_str())
        .filter(|s| !s.is_empty())
        .map(|s| format!("\"{s}\""))
        .collect();
    if names.is_empty() {
        return None;
    }
    files.into_iter().find_map(|f| {
        let text = fs::read_to_string(&f).ok()?;
        names
            .iter()
            .any(|n| text.contains(n.as_str()))
            .then(|| f.file_stem()?.to_str().map(str::to_owned))
            .flatten()
    })
}

/// What the page sent, checked: the words (or a quick choice), the box
/// and what is under it.
pub(crate) fn checked(v: &Value) -> Result<Value> {
    let words = v["words"].as_str().unwrap_or("").trim();
    let choice = v["choice"].as_str().filter(|c| !c.is_empty());
    if let Some(c) = choice
        && !CHOICES.contains(&c)
    {
        bail!(
            "{c} isn't one of the quick choices ({})",
            CHOICES.join(", ")
        );
    }
    if words.is_empty() && choice.is_none() {
        bail!("say what is wrong, or pick one of the quick choices");
    }
    let bx = v["box"]
        .as_array()
        .filter(|b| b.len() == 4 && b.iter().all(Value::is_number))
        .context("the box: [x, y, w, h]")?;
    let under: Vec<Value> = v["under"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(Value::is_object)
        .collect();
    Ok(json!({
        "words": words,
        "choice": choice,
        "box": bx,
        "under": under,
    }))
}

/// The thing a report is about: the topmost under the pointer (the page
/// gives them topmost first), with its actor when the theme names one.
pub(crate) fn asset(game_dir: &Path, theme: Option<&str>, under: &[Value]) -> Value {
    let Some(top) = under.first() else {
        return Value::Null;
    };
    let mut a = json!({});
    for k in ["what", "kind", "picture", "art"] {
        if let Some(s) = top[k].as_str().filter(|s| !s.is_empty()) {
            a[k] = json!(s);
        }
    }
    if let Some(actor) = actor_for(game_dir, theme, top) {
        a["actor"] = json!(actor);
    }
    a
}

/// The asset in a few words, for the row's name and note: the actor, else
/// the theme's art file, else the picture, else the kind.
pub(crate) fn asset_words(a: &Value) -> String {
    if let Some(x) = a["actor"].as_str() {
        return format!("the actor {x}");
    }
    let kind = a["kind"].as_str().filter(|k| !k.is_empty());
    let pic = a["art"].as_str().or_else(|| a["picture"].as_str());
    match (pic, kind) {
        (Some(p), Some(k)) => format!("{k}'s picture {p}"),
        (Some(p), None) => format!("the picture {p}"),
        (None, Some(k)) => format!("the {k}"),
        (None, None) => "nothing the model draws there (the level or the background)".into(),
    }
}

/// The row's name: `report-` and the asset's own name, made unique
/// against `taken`.
pub(crate) fn row_name(a: &Value, taken: &[String]) -> String {
    let stem = a["actor"]
        .as_str()
        .or_else(|| a["art"].as_str())
        .or_else(|| a["picture"].as_str())
        .or_else(|| a["kind"].as_str())
        .map(|s| {
            Path::new(s)
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or(s)
                .to_owned()
        })
        .unwrap_or_else(|| "screen".into());
    let mut slug: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-');
    let mut base = format!("report-{}", if slug.is_empty() { "screen" } else { slug });
    base.truncate(56);
    let base = base.trim_end_matches('-').to_owned();
    let mut name = base.clone();
    let mut k = 2;
    while taken.contains(&name) {
        name = format!("{base}-{k}");
        k += 1;
    }
    name
}

/// The next free report number in `dir`.
pub(crate) fn next_number(dir: &Path) -> u32 {
    fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let n = e.file_name();
                    let n = n.to_str()?;
                    n.strip_suffix(".toml")?.parse::<u32>().ok()
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
        + 1
}

/// Writes report `record` as the next `NNN.toml` of `dir`: its number and
/// its file. The file is made new, never written over: a number another
/// report took a moment before is passed and the next tried (GitHub issue
/// 284: two reports at once took one number, and the second replaced the
/// first).
pub(crate) fn write(dir: &Path, record: &Value) -> Result<(u32, PathBuf)> {
    fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    write_from(dir, record, next_number(dir))
}

/// [`write`] from number `n` on.
fn write_from(dir: &Path, record: &Value, mut n: u32) -> Result<(u32, PathBuf)> {
    use std::io::Write as _;
    loop {
        let mut r = record.clone();
        r["n"] = json!(n);
        let path = dir.join(format!("{n:03}.toml"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(text(&r)?.as_bytes())
                    .with_context(|| format!("writing {}", path.display()))?;
                return Ok((n, path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e).with_context(|| format!("making {}", path.display())),
        }
    }
}

/// A report's text: the format line as a comment, then the record as TOML
/// (nulls left out).
pub(crate) fn text(record: &Value) -> Result<String> {
    let t: toml::Value = serde_json::from_value(no_nulls(record.clone()))
        .context("a report is a table of words, numbers and lists")?;
    Ok(format!("# {FORMAT}\n{}", toml::to_string(&t)?))
}

/// `v` with every null left out, as TOML has none.
fn no_nulls(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.into_iter()
                .filter(|(_, x)| !x.is_null())
                .map(|(k, x)| (k, no_nulls(x)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(
            a.into_iter()
                .filter(|x| !x.is_null())
                .map(no_nulls)
                .collect(),
        ),
        x => x,
    }
}

/// The row a report makes: the asset, the report's file (from the games
/// checkout's top) and the person's words, status `next` so the loop
/// takes it, with the frame's link added by the caller.
pub(crate) fn row(name: &str, report: &Value, file: &str) -> Value {
    let a = &report["asset"];
    let said = match (report["choice"].as_str(), report["words"].as_str()) {
        (Some(c), Some(w)) if !w.is_empty() => format!("{c}: {w}"),
        (Some(c), _) => c.to_owned(),
        (None, Some(w)) => w.to_owned(),
        _ => String::new(),
    };
    let at = match report["model_frame"].as_u64() {
        Some(f) => format!(" at the model's frame {f}"),
        None => String::new(),
    };
    let mut r = json!({
        "mechanic": name,
        "status": "next",
        "by": "person",
        "note": format!("Reported from play about {}{at}: \"{said}\". The report is {file}.", asset_words(a)),
        "report": file,
        "asset": a,
    });
    if let Some(t) = report["theme"].as_str() {
        r["look"] = json!(t);
    }
    r
}

/// Every report file of the game's checkout folder `game_dir`: the game's
/// own and each theme's.
pub(crate) fn report_files(game_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![game_dir.join("reports")];
    if let Ok(rd) = fs::read_dir(game_dir.join("themes")) {
        let mut themes: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("-src"))
            })
            .map(|p| p.join("reports"))
            .collect();
        themes.sort();
        dirs.extend(themes);
    }
    let mut out = Vec::new();
    for d in dirs {
        let mut files: Vec<PathBuf> = fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        out.extend(files);
    }
    out
}

/// Closes each open report of `game_dir` whose row is done: `done` holds
/// the names of the game's rows done (in its quest log or its archive).
/// The report's `state` becomes `closed`, with `closed_ms` `now`. The
/// files closed.
pub(crate) fn close_done(game_dir: &Path, done: &[String], now: u64) -> Result<Vec<PathBuf>> {
    let mut closed = Vec::new();
    for f in report_files(game_dir) {
        let Ok(t) = fs::read_to_string(&f) else {
            continue;
        };
        let Ok(r) = toml::from_str::<toml::Value>(&t) else {
            continue;
        };
        let mut r: Value = serde_json::to_value(r)?;
        let row = r["row"].as_str().unwrap_or("");
        if r["state"] != json!("open") || !done.iter().any(|d| d == row) {
            continue;
        }
        r["state"] = json!("closed");
        r["closed_ms"] = json!(now);
        let tmp = f.with_extension("toml.tmp");
        fs::write(&tmp, text(&r)?).with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, &f).with_context(|| format!("writing {}", f.display()))?;
        closed.push(f);
    }
    Ok(closed)
}

/// [`close_done`] for game `game` of the home: its rows done in the quest
/// log and its archive.
pub(crate) fn close_with_rows(
    paths: &gp_evidence::Paths,
    game: &str,
    game_dir: &Path,
) -> Result<Vec<PathBuf>> {
    let q = super::session::queue_file(paths, game)
        .map(|f| super::session::read_queue(&f))
        .unwrap_or_default();
    let done: Vec<String> = q
        .iter()
        .filter(|r| r["status"] == json!("done"))
        .chain(super::archive::read_archive(&paths.home, game).iter())
        .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
        .collect();
    close_done(game_dir, &done, gp_mcp::asks::now_ms())
}

/// A new report's row name ([`row_name`]) free in game `game`'s quest log
/// `q` and in its archive: a report closes when a row of its name is done
/// in either ([`close_with_rows`]), so a name the archive holds would
/// close the new report at once.
pub(crate) fn new_row_name(home: &Path, game: &str, asset: &Value, q: &[Value]) -> String {
    let taken: Vec<String> = q
        .iter()
        .chain(super::archive::read_archive(home, game).iter())
        .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
        .collect();
    row_name(asset, &taken)
}

/// The row's `frames` for a clip starting at `start` whose pointed frame
/// is `frame`: the last two seconds up to it.
pub(crate) fn frames_to(start: u64, frame: u64) -> String {
    let b = frame.saturating_sub(start);
    format!("{}-{b}", b.saturating_sub(120))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("themes/moss-paper")).unwrap();
        d
    }

    /// A report about a theme's pictures goes to the theme's records, any
    /// other to the game's, and a name that isn't a folder's is the game's.
    #[test]
    fn a_report_goes_to_the_themes_records_or_the_games() {
        let d = game();
        let g = d.path();
        assert_eq!(
            reports_dir(g, Some("moss-paper")),
            g.join("themes/moss-paper-src/reports")
        );
        assert_eq!(reports_dir(g, None), g.join("reports"));
        assert_eq!(reports_dir(g, Some("no-such")), g.join("reports"));
        assert_eq!(reports_dir(g, Some("../x")), g.join("reports"));
        assert_eq!(theme_of(Some("game")), None);
        assert_eq!(theme_of(Some("moss-paper")), Some("moss-paper"));
    }

    /// The topmost thing is the asset; an actor record naming its kind or
    /// art file names the actor, and without one the picture is named.
    #[test]
    fn the_asset_is_the_topmost_thing_and_its_actor_when_a_record_names_it() {
        let d = game();
        let g = d.path();
        let under = vec![
            json!({"what": "body", "kind": "frog", "picture": "sprites/frog_0.png", "art": "art/frog-hop.png"}),
            json!({"what": "body", "kind": "fly", "picture": "sprites/fly.png"}),
        ];
        let a = asset(g, Some("moss-paper"), &under);
        assert_eq!(a["kind"], "frog");
        assert_eq!(a["art"], "art/frog-hop.png");
        assert!(a.get("actor").is_none(), "{a}");
        assert_eq!(asset_words(&a), "frog's picture art/frog-hop.png");
        fs::create_dir_all(g.join("themes/moss-paper-src/actors")).unwrap();
        fs::write(
            g.join("themes/moss-paper-src/actors/hopper.toml"),
            "kinds = [\"frog\"]\n",
        )
        .unwrap();
        let a = asset(g, Some("moss-paper"), &under);
        assert_eq!(a["actor"], "hopper");
        assert_eq!(asset_words(&a), "the actor hopper");
        assert_eq!(asset(g, None, &[]), Value::Null);
        assert_eq!(
            asset_words(&Value::Null),
            "nothing the model draws there (the level or the background)"
        );
    }

    /// Words or a quick choice are needed, and a box of four numbers.
    #[test]
    fn a_report_needs_words_or_a_choice_and_a_box() {
        let ok = checked(&json!({"words": " too big ", "box": [1, 2, 16, 16]})).unwrap();
        assert_eq!(ok["words"], "too big");
        assert!(checked(&json!({"choice": "look", "box": [1, 2, 3, 4]})).is_ok());
        assert!(checked(&json!({"box": [1, 2, 3, 4]})).is_err());
        assert!(checked(&json!({"choice": "taste", "box": [1, 2, 3, 4]})).is_err());
        assert!(checked(&json!({"words": "x", "box": [1, 2]})).is_err());
    }

    /// GitHub issue 276: a report closes with its row. Once the row is
    /// done (in the quest log or the archive) the report's state is
    /// closed; a report whose row is not done stays open.
    #[test]
    fn a_report_closes_when_its_row_is_done() {
        let d = game();
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let r = |row: &str| {
            json!({"words": "cut off", "state": "open", "row": row, "theme": "moss-paper",
                "box": [1, 2, 3, 4], "asset": {"kind": "frog"}})
        };
        let theme = reports_dir(d.path(), Some("moss-paper"));
        let game_dir = reports_dir(d.path(), None);
        let (_, a) = write(&theme, &r("report-frog")).unwrap();
        let (_, b) = write(&game_dir, &r("report-fly")).unwrap();
        let (_, c) = write(&game_dir, &r("report-old")).unwrap();
        let state = |f: &Path| -> Value {
            let t = fs::read_to_string(f).unwrap();
            assert!(t.starts_with("# gp-report 1\n"), "{t}");
            serde_json::to_value(toml::from_str::<toml::Value>(&t).unwrap()).unwrap()
        };
        let q = crate::mechanic::session::queue_file(&paths, "mosshop").unwrap();
        crate::mechanic::session::write_queue(
            &q,
            &[
                json!({"mechanic": "report-frog", "status": "done"}),
                json!({"mechanic": "report-fly", "status": "next"}),
            ],
        )
        .unwrap();
        let closed = close_with_rows(&paths, "mosshop", d.path()).unwrap();
        assert_eq!(closed, vec![a.clone()]);
        assert_eq!(state(&a)["state"], "closed");
        assert!(state(&a)["closed_ms"].is_number());
        assert_eq!(state(&a)["words"], "cut off", "the person's words stay");
        assert_eq!(state(&b)["state"], "open");
        assert_eq!(state(&c)["state"], "open");
        // Done again: nothing more to close.
        assert!(
            close_with_rows(&paths, "mosshop", d.path())
                .unwrap()
                .is_empty()
        );
        // A row done and archived since is done too.
        assert_eq!(
            close_done(d.path(), &["report-old".into()], 7).unwrap(),
            vec![c.clone()]
        );
        assert_eq!(state(&c)["closed_ms"], 7);
    }

    /// A report of a thing reported before, whose row is done and archived,
    /// gets a row of a new name, and stays open while that row is open.
    #[test]
    fn a_new_report_doesnt_take_an_archived_rows_name() {
        let d = game();
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let archive = crate::mechanic::archive::archive_file(home.path(), "mosshop");
        fs::create_dir_all(archive.parent().unwrap()).unwrap();
        crate::mechanic::session::write_queue(
            &archive,
            &[json!({"mechanic": "report-frog", "status": "done"})],
        )
        .unwrap();
        let q = crate::mechanic::session::queue_file(&paths, "mosshop").unwrap();
        crate::mechanic::session::write_queue(&q, &[]).unwrap();
        let asset = json!({"kind": "frog"});
        let name = new_row_name(home.path(), "mosshop", &asset, &[]);
        assert_eq!(name, "report-frog-2");
        crate::mechanic::session::write_queue(
            &q,
            &[json!({"mechanic": name, "status": "in line"})],
        )
        .unwrap();
        let dir = reports_dir(d.path(), None);
        let (_, f) = write(
            &dir,
            &json!({"words": "again", "state": "open", "row": name, "asset": asset}),
        )
        .unwrap();
        assert!(
            close_with_rows(&paths, "mosshop", d.path())
                .unwrap()
                .is_empty()
        );
        let t = fs::read_to_string(&f).unwrap();
        assert!(t.contains("state = \"open\""), "{t}");
    }

    /// Reports are numbered in their folder and written as TOML under the
    /// format line, nulls left out; the row names the asset and the file.
    #[test]
    fn reports_are_numbered_and_the_row_names_the_asset() {
        let d = game();
        let dir = reports_dir(d.path(), Some("moss-paper"));
        let r = json!({"words": "the frog is cut off", "choice": null, "theme": "moss-paper",
            "model_frame": 412, "box": [96, 120, 16, 16],
            "asset": {"kind": "frog", "picture": "sprites/frog_0.png"}});
        let (n, f) = write(&dir, &r).unwrap();
        assert_eq!(
            (n, f.file_name().unwrap().to_str().unwrap()),
            (1, "001.toml")
        );
        let (n, _) = write(&dir, &r).unwrap();
        assert_eq!(n, 2);
        let t = fs::read_to_string(&f).unwrap();
        assert!(t.starts_with("# gp-report 1\n"), "{t}");
        let back: toml::Value = toml::from_str(&t).unwrap();
        assert_eq!(back["model_frame"].as_integer(), Some(412));
        assert_eq!(back["asset"]["kind"].as_str(), Some("frog"));
        assert!(back.get("choice").is_none());
        let name = row_name(&r["asset"], &["report-frog-0".into()]);
        assert_eq!(name, "report-frog-0-2");
        let row = row(&name, &r, "mosshop/themes/moss-paper-src/reports/001.toml");
        assert_eq!(row["status"], "next");
        assert_eq!(row["look"], "moss-paper");
        assert_eq!(row["asset"]["picture"], "sprites/frog_0.png");
        let note = row["note"].as_str().unwrap();
        assert!(
            note.contains("frog's picture sprites/frog_0.png at the model's frame 412"),
            "{note}"
        );
        assert!(note.contains("reports/001.toml"), "{note}");
        assert_eq!(frames_to(100, 400), "180-300");
        assert_eq!(frames_to(0, 50), "0-50");
    }

    /// GitHub issue 284: reports written at once each take a number of
    /// their own, and none replaces another.
    #[test]
    fn reports_written_at_once_each_keep_their_own_file() {
        let d = game();
        let dir = reports_dir(d.path(), None);
        let at_once = 8;
        let gate = std::sync::Arc::new(std::sync::Barrier::new(at_once));
        let made: Vec<_> = (0..at_once)
            .map(|i| {
                let (dir, gate) = (dir.clone(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    write(&dir, &json!({"words": format!("report {i}")})).unwrap()
                })
            })
            .collect();
        let mut numbers: Vec<u32> = made.into_iter().map(|t| t.join().unwrap().0).collect();
        numbers.sort_unstable();
        assert_eq!(numbers, (1..=at_once as u32).collect::<Vec<_>>());
        let mut words: Vec<String> = (1..=at_once)
            .map(|n| {
                let t = fs::read_to_string(dir.join(format!("{n:03}.toml"))).unwrap();
                toml::from_str::<toml::Value>(&t).unwrap()["words"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        words.sort();
        let mut want: Vec<String> = (0..at_once).map(|i| format!("report {i}")).collect();
        want.sort();
        assert_eq!(words, want, "no report replaced another");
    }

    /// A number taken after it was counted (another report's, a moment
    /// before) is passed and the next tried, and that file is left as it
    /// was.
    #[test]
    fn a_number_taken_after_the_count_is_passed_and_its_file_kept() {
        let d = game();
        let dir = reports_dir(d.path(), None);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("001.toml"), "# kept\n").unwrap();
        let (n, f) = write_from(&dir, &json!({"words": "a"}), 1).unwrap();
        assert_eq!(n, 2);
        assert!(f.ends_with("002.toml"));
        assert_eq!(
            fs::read_to_string(dir.join("001.toml")).unwrap(),
            "# kept\n"
        );
    }
}
