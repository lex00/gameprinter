//! Refit rounds: pictures of the theme an approved pose draws, fitted
//! again with no paid call (a half cut again from the approved picture,
//! say), put on the pending list as a round, old beside new, for the
//! owner's verdict before they go into the theme (GitHub issues 247 and
//! 253).
//!
//! `RUN/refits.jsonl`, in the theme's run folder, only ever added to, has
//! a line for each round put and for each verdict on one:
//!
//! ```json
//! {"at_ms":1796760100000,"kind":"round","id":"Y02-1796760100000","cell":"Y02","art":"/HOME/themes/agame/alook/theme","files":[{"file":"sprites/guest-a.png","old":"<64 hex>","new":"<64 hex>"}],"words":"the left half cut again","by":"agent"}
//! {"at_ms":1796760200000,"kind":"approved","id":"Y02-1796760100000","by":"page"}
//! {"at_ms":1796760300000,"kind":"sent_back","id":"Y02-1796760100000","words":"the seam shows","by":"chat"}
//! ```
//!
//! A round's pictures, old and new, are kept by their sha256 in
//! `RUN/refits/SHA.png`, so the page shows both whatever the theme holds
//! later. An approval writes each new picture over its file in the art
//! folder the round names, refused with nothing written when a file is no
//! longer the old picture; the source's verdicts (`gp-verdict 1`) get an
//! approval of each file (`file/PATH`). A send-back keeps the owner's
//! words, and the round waits sent back until a newer round of its pose is
//! put. Landing the approved pictures in the games checkout is the
//! agent's, as for any approval.

use std::path::{Component, Path, PathBuf};

use gp_mcp::pose;
use serde::{Deserialize, Serialize};

/// The file in the run folder.
pub const FILE: &str = "refits.jsonl";
/// The folder the rounds' pictures are kept in.
pub const PICTURES: &str = "refits";

/// One picture of a round: the theme's file and its old and new sha256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Its path in the art folder.
    pub file: String,
    pub old: String,
    pub new: String,
}

/// One line of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub at_ms: u64,
    /// `round`, `approved` or `sent_back`.
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cell: String,
    /// The art folder the round's files are in (a round's line).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Change>,
    /// A round's: the agent's why. A verdict's: the owner's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub by: String,
}

/// A round with its last verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    pub line: Line,
    /// Its number among its pose's rounds, from 1.
    pub number: u32,
    pub verdict: Option<Line>,
}

pub fn path(run: &Path) -> PathBuf {
    run.join(FILE)
}

/// A kept picture's file.
pub fn picture(run: &Path, sha: &str) -> PathBuf {
    run.join(PICTURES).join(format!("{sha}.png"))
}

fn sha(bytes: &[u8]) -> String {
    gp_theme_records::verdict::sha256_hex(bytes)
}

fn add(run: &Path, l: &Line) -> Result<(), String> {
    gp_evidence::jsonl::append_value(&path(run), l)
        .map_err(|e| format!("writing {}: {e}", path(run).display()))
}

/// Every round of the run, oldest first, each with its last verdict.
pub fn rounds(run: &Path) -> Vec<Round> {
    let lines: Vec<Line> = std::fs::read_to_string(path(run))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let mut out: Vec<Round> = Vec::new();
    for l in lines {
        if l.kind == "round" {
            let number = out.iter().filter(|r| r.line.cell == l.cell).count() as u32 + 1;
            out.push(Round {
                line: l,
                number,
                verdict: None,
            });
        } else if let Some(r) = out.iter_mut().find(|r| r.line.id == l.id) {
            r.verdict = Some(l);
        }
    }
    out
}

/// The rounds that wait for the owner: not approved, and with no newer
/// round of their pose put since (a sent-back one waits, with the words,
/// until then).
pub fn waiting(run: &Path) -> Vec<Round> {
    let all = rounds(run);
    all.iter()
        .filter(|r| match &r.verdict {
            None => !all
                .iter()
                .any(|x| x.line.cell == r.line.cell && x.line.at_ms > r.line.at_ms),
            Some(v) if v.kind == "sent_back" => !all
                .iter()
                .any(|x| x.line.cell == r.line.cell && x.line.at_ms > v.at_ms),
            Some(_) => false,
        })
        .cloned()
        .collect()
}

/// A path in the art folder that stays in it.
fn inside(file: &str) -> bool {
    let p = Path::new(file);
    !file.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Puts a round on the list: `files` are each theme file (its path in
/// `art`) with the picture fitted again for it. The pose must be approved,
/// each file must be in the art folder and each new picture must differ
/// from it. Every file is checked before anything is written.
pub fn put(
    run: &Path,
    art: &Path,
    cell: &str,
    files: &[(String, PathBuf)],
    words: &str,
) -> Result<Round, String> {
    let (changes, kept) = prepare(run, art, cell, files)?;
    std::fs::create_dir_all(run.join(PICTURES))
        .map_err(|e| format!("{}: {e}", run.join(PICTURES).display()))?;
    for (s, b) in &kept {
        std::fs::write(picture(run, s), b)
            .map_err(|e| format!("writing {}: {e}", picture(run, s).display()))?;
    }
    let at_ms = gp_mcp::asks::now_ms();
    let line = Line {
        at_ms,
        kind: "round".to_owned(),
        id: format!("{cell}-{at_ms}"),
        cell: cell.to_owned(),
        art: art.display().to_string(),
        files: changes,
        words: words.trim().to_owned(),
        by: "agent".to_owned(),
    };
    add(run, &line)?;
    let id = line.id.clone();
    rounds(run)
        .into_iter()
        .find(|r| r.line.id == id)
        .ok_or_else(|| format!("{id}: not read back"))
}

/// Checks a round [`put`] would put, writing nothing.
pub fn check_put(
    run: &Path,
    art: &Path,
    cell: &str,
    files: &[(String, PathBuf)],
) -> Result<(), String> {
    prepare(run, art, cell, files).map(|_| ())
}

/// A round's changes and the pictures to keep, every file checked.
type Prepared = (Vec<Change>, Vec<(String, Vec<u8>)>);

fn prepare(
    run: &Path,
    art: &Path,
    cell: &str,
    files: &[(String, PathBuf)],
) -> Result<Prepared, String> {
    if !pose::read(run, cell).is_some_and(|r| r.approved) {
        return Err(format!(
            "{cell} is not an approved pose of this run: a refit round is of an approved pose's pictures"
        ));
    }
    if files.is_empty() {
        return Err(format!("{cell}: a refit names its files: FILE=PICTURE"));
    }
    let mut changes = Vec::new();
    let mut kept: Vec<(String, Vec<u8>)> = Vec::new();
    let mut problems = Vec::new();
    for (file, new) in files {
        if !inside(file) {
            problems.push(format!("{file} is no path inside the theme's art folder"));
            continue;
        }
        let Ok(old) = std::fs::read(art.join(file)) else {
            problems.push(format!(
                "{file} is not in {}: a refit changes a picture the theme has",
                art.display()
            ));
            continue;
        };
        let Ok(bytes) = std::fs::read(new) else {
            problems.push(format!("{}: can't be read", new.display()));
            continue;
        };
        if gp_theme::pix::Rgba::from_png(&bytes).is_err() {
            problems.push(format!("{}: is no PNG", new.display()));
            continue;
        }
        let (o, n) = (sha(&old), sha(&bytes));
        if o == n {
            problems.push(format!("{file}: the new picture is the one the theme has"));
            continue;
        }
        changes.push(Change {
            file: file.clone(),
            old: o.clone(),
            new: n.clone(),
        });
        kept.push((o, old));
        kept.push((n, bytes));
    }
    if !problems.is_empty() {
        return Err(problems.join("\n  "));
    }
    Ok((changes, kept))
}

/// Whether round `r` still waits for a verdict, read again just before
/// one is written: its pose still approved, not judged already, and the
/// newest round of its pose. Err says why not; nothing is written then.
fn waits_now(run: &Path, r: &Round, all: &[Round]) -> Result<(), String> {
    let (cell, n) = (&r.line.cell, r.number);
    if let Some(v) = &r.verdict {
        return Err(if v.kind == "approved" {
            format!(
                "{cell} refit {n} is approved already ({}); nothing was changed",
                v.by
            )
        } else {
            format!(
                "{cell} refit {n} was sent back already ({}); a newer round answers it, and nothing was changed",
                v.by
            )
        });
    }
    if let Some(newer) = all
        .iter()
        .find(|x| x.line.cell == *cell && x.line.at_ms > r.line.at_ms)
    {
        return Err(format!(
            "{cell} refit {n} is superseded by refit {}; nothing was changed",
            newer.number
        ));
    }
    if !pose::read(run, cell).is_some_and(|p| p.approved) {
        return Err(format!(
            "{cell} is no longer approved, so its refit {n} can't be judged; nothing was changed"
        ));
    }
    Ok(())
}

/// Checks a verdict on round `id` as [`verdict`] would give it, writing
/// nothing: the round waits now ([`waits_now`]), the kind is one, a
/// send-back has words, and for an approval each file of the theme is
/// still the old picture and its new one is kept. Gives the round. A
/// command that writes more than one thing checks each first.
pub fn check(run: &Path, id: &str, kind: &str, words: &str) -> Result<Round, String> {
    let all = rounds(run);
    let Some(r) = all.iter().find(|r| r.line.id == id).cloned() else {
        return Err(format!("{id} is no refit round of this run"));
    };
    waits_now(run, &r, &all)?;
    match kind {
        "approved" => {
            let art = PathBuf::from(&r.line.art);
            for c in &r.line.files {
                let now = std::fs::read(art.join(&c.file))
                    .map(|b| sha(&b))
                    .unwrap_or_default();
                // The new picture there already is an approval cut off
                // after it wrote this file: taken as written.
                if now != c.old && now != c.new {
                    return Err(format!(
                        "{}: the theme's picture changed since the round was put, so nothing was approved. The page shows it as it is now.",
                        c.file
                    ));
                }
                if !picture(run, &c.new).is_file() {
                    return Err(format!(
                        "{}: its new picture is not kept, so nothing was approved",
                        c.file
                    ));
                }
            }
        }
        "sent_back" if words.trim().is_empty() => {
            return Err("say what is wrong, in your words: a send-back keeps them".to_owned());
        }
        "sent_back" => {}
        k => {
            return Err(format!(
                "{k:?} is no verdict on a refit: approved or sent_back"
            ));
        }
    }
    Ok(r)
}

/// The owner's verdict on round `id`: `approved` writes its new pictures
/// into the theme; `sent_back` keeps their words, which it needs. Refused
/// with nothing written when the round is not waiting, or, for an
/// approval, when a file of the theme is no longer the old picture. The
/// round must still wait: its pose approved, not judged, not superseded by
/// a newer round of its pose ([`waits_now`]).
pub fn verdict(run: &Path, id: &str, kind: &str, words: &str, by: &str) -> Result<Line, String> {
    let r = check(run, id, kind, words)?;
    let art = PathBuf::from(&r.line.art);
    match kind {
        "approved" => {
            for c in &r.line.files {
                let now = std::fs::read(art.join(&c.file))
                    .map(|b| sha(&b))
                    .unwrap_or_default();
                // A file that is the new picture already was written by an
                // approval that failed after it: taken as written.
                if now != c.old && now != c.new {
                    return Err(format!(
                        "{}: the theme's picture changed since the round was put, so nothing was approved. The page shows it as it is now.",
                        c.file
                    ));
                }
                if !picture(run, &c.new).is_file() {
                    return Err(format!(
                        "{}: its new picture is not kept, so nothing was approved",
                        c.file
                    ));
                }
            }
            write_all(run, &art, &r.line.files)?;
        }
        "sent_back" => {
            if words.trim().is_empty() {
                return Err("say what is wrong, in your words: a send-back keeps them".to_owned());
            }
        }
        k => {
            return Err(format!(
                "{k:?} is no verdict on a refit: approved or sent_back"
            ));
        }
    }
    let line = Line {
        at_ms: gp_mcp::asks::now_ms(),
        kind: kind.to_owned(),
        id: id.to_owned(),
        cell: r.line.cell.clone(),
        art: String::new(),
        files: Vec::new(),
        words: words.trim().to_owned(),
        by: by.to_owned(),
    };
    add(run, &line)?;
    // The same, as the one verdict type, in the theme's source.
    if let Some(src) = crate::theme_verdict::src_of_run(run) {
        use gp_theme_records::verdict::{Kind, OWNER, Verdict};
        let k = if kind == "approved" {
            Kind::Approve
        } else {
            Kind::RequestChanges
        };
        let vs: Vec<Verdict> = r
            .line
            .files
            .iter()
            .map(|c| {
                Verdict::new(
                    &format!("file/{}", c.file),
                    &c.new,
                    k,
                    words,
                    OWNER,
                    line.at_ms,
                )
                .given(by)
            })
            .collect();
        gp_theme_records::verdict::append(&src, &vs)?;
    }
    Ok(line)
}

/// Writes each file's new picture into the theme: all to temp names beside
/// their files first, then each renamed over its file. A temp that can't
/// be written takes the others away, and the theme is as it was.
fn write_all(run: &Path, art: &Path, files: &[Change]) -> Result<(), String> {
    let mut temps: Vec<(PathBuf, PathBuf)> = Vec::new();
    for c in files {
        let to = art.join(&c.file);
        let tmp = to.with_extension("png.refit");
        if let Err(e) = std::fs::copy(picture(run, &c.new), &tmp) {
            let _ = std::fs::remove_file(&tmp);
            for (t, _) in &temps {
                let _ = std::fs::remove_file(t);
            }
            return Err(format!(
                "writing {}: {e}; nothing was approved",
                to.display()
            ));
        }
        temps.push((tmp, to));
    }
    for (tmp, to) in &temps {
        std::fs::rename(tmp, to).map_err(|e| format!("writing {}: {e}", to.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_pending::tests::{made, record};
    use gp_theme::pix::Rgba;

    fn png(c: u8) -> Vec<u8> {
        let mut img = Rgba::new(4, 4);
        img.pixels.fill([c, 10, 10, 255]);
        img.png()
    }

    /// A run with Y02 approved and Y01 not, an art folder with Y02's
    /// picture, and a picture fitted again for it.
    pub(crate) fn made_up(d: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let run = pose::run_dir(d, "agame", "alook");
        let y02 = made(&run, "Y02", 1000);
        record(&run, "Y02", "guest", Some((&y02, 2000)));
        record(&run, "Y01", "guest", None);
        made(&run, "Y01", 1500);
        let art = d.join("theme");
        std::fs::create_dir_all(art.join("sprites")).unwrap();
        std::fs::write(art.join("sprites/guest-a.png"), png(1)).unwrap();
        let new = d.join("refit-a.png");
        std::fs::write(&new, png(2)).unwrap();
        (run, art, new)
    }

    /// A round is put only for an approved pose's file that the theme has,
    /// with a new picture; both pictures are kept; it waits until approved,
    /// which writes the new picture into the theme, and an approval on a
    /// theme that moved on is refused with nothing written; a send-back
    /// keeps the words and waits until a newer round.
    #[test]
    fn a_refit_round_waits_old_beside_new_until_judged() {
        let d = tempfile::tempdir().unwrap();
        let (run, art, new) = made_up(d.path());
        let f = |p: &Path| vec![("sprites/guest-a.png".to_owned(), p.to_owned())];
        assert!(
            put(&run, &art, "Y01", &f(&new), "")
                .unwrap_err()
                .contains("not an approved pose")
        );
        assert!(put(&run, &art, "Y02", &[("../x.png".into(), new.clone())], "").is_err());
        assert!(
            put(
                &run,
                &art,
                "Y02",
                &[("sprites/none.png".into(), new.clone())],
                ""
            )
            .is_err()
        );
        let same = d.path().join("same.png");
        std::fs::write(&same, png(1)).unwrap();
        assert!(
            put(&run, &art, "Y02", &f(&same), "")
                .unwrap_err()
                .contains("the one the theme has")
        );
        assert!(!path(&run).exists(), "a refusal wrote nothing");

        let r = put(&run, &art, "Y02", &f(&new), "the left half cut again").unwrap();
        assert_eq!(r.number, 1);
        let c = &r.line.files[0];
        assert_eq!(
            (c.old.as_str(), c.new.as_str()),
            (sha(&png(1)).as_str(), sha(&png(2)).as_str())
        );
        assert!(picture(&run, &c.old).is_file() && picture(&run, &c.new).is_file());
        assert_eq!(waiting(&run).len(), 1);

        // Sent back: it waits with the words until a newer round.
        assert!(verdict(&run, &r.line.id, "sent_back", " ", "page").is_err());
        verdict(&run, &r.line.id, "sent_back", "the seam shows", "chat").unwrap();
        let w = waiting(&run);
        assert_eq!(w[0].verdict.as_ref().unwrap().words, "the seam shows");
        std::thread::sleep(std::time::Duration::from_millis(2));
        let new2 = d.path().join("refit-b.png");
        std::fs::write(&new2, png(3)).unwrap();
        let r2 = put(&run, &art, "Y02", &f(&new2), "cut at the seam").unwrap();
        assert_eq!(r2.number, 2);
        let w = waiting(&run);
        assert_eq!(
            w.iter().map(|r| r.line.id.as_str()).collect::<Vec<_>>(),
            [r2.line.id.as_str()]
        );

        // The theme moved on: refused, nothing written.
        std::fs::write(art.join("sprites/guest-a.png"), png(9)).unwrap();
        let e = verdict(&run, &r2.line.id, "approved", "", "page").unwrap_err();
        assert!(e.contains("changed since the round was put"), "{e}");
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(9)
        );
        std::fs::write(art.join("sprites/guest-a.png"), png(1)).unwrap();

        let v = verdict(&run, &r2.line.id, "approved", "", "page").unwrap();
        assert_eq!((v.kind.as_str(), v.by.as_str()), ("approved", "page"));
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(3)
        );
        assert!(waiting(&run).is_empty());
        assert!(
            verdict(&run, &r2.line.id, "approved", "", "page")
                .unwrap_err()
                .contains("approved already")
        );
    }

    /// GitHub issue 247: an approval whose second file can't be written
    /// writes neither and no verdict, and can be given again; one cut off
    /// after its first file was written takes that file as written.
    #[cfg(unix)]
    #[test]
    fn an_approval_is_written_whole_or_not_at_all() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let (run, art, new) = made_up(d.path());
        std::fs::create_dir_all(art.join("other")).unwrap();
        std::fs::write(art.join("other/guest-b.png"), png(4)).unwrap();
        let new_b = d.path().join("refit-b.png");
        std::fs::write(&new_b, png(5)).unwrap();
        let files = [
            ("sprites/guest-a.png".to_owned(), new),
            ("other/guest-b.png".to_owned(), new_b),
        ];
        let r = put(&run, &art, "Y02", &files, "both").unwrap();
        let other = art.join("other");
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o555)).unwrap();
        let e = verdict(&run, &r.line.id, "approved", "", "page");
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(e.unwrap_err().contains("guest-b.png"));
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(1)
        );
        assert_eq!(
            std::fs::read(art.join("other/guest-b.png")).unwrap(),
            png(4)
        );
        assert!(!art.join("sprites/guest-a.png.refit").exists());
        assert_eq!(waiting(&run).len(), 1, "no verdict written");
        // Cut off after the first file: the retry goes through.
        std::fs::write(art.join("sprites/guest-a.png"), png(2)).unwrap();
        verdict(&run, &r.line.id, "approved", "", "page").unwrap();
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(2)
        );
        assert_eq!(
            std::fs::read(art.join("other/guest-b.png")).unwrap(),
            png(5)
        );
        assert!(waiting(&run).is_empty());
    }

    /// GitHub issue 247: a verdict reads again, just before it writes,
    /// that the round still waits: a superseded round, one sent back, and
    /// one whose pose was unapproved since are refused with nothing
    /// written, the theme's picture left as it is.
    #[test]
    fn a_verdict_is_refused_on_a_round_that_no_longer_waits() {
        let d = tempfile::tempdir().unwrap();
        let (run, art, new) = made_up(d.path());
        let f = |p: &Path| vec![("sprites/guest-a.png".to_owned(), p.to_owned())];
        let r1 = put(&run, &art, "Y02", &f(&new), "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let new2 = d.path().join("refit-b.png");
        std::fs::write(&new2, png(3)).unwrap();
        let r2 = put(&run, &art, "Y02", &f(&new2), "").unwrap();
        let lines = || std::fs::read_to_string(path(&run)).unwrap();
        let before = lines();
        // Superseded by a newer round of its pose.
        let e = verdict(&run, &r1.line.id, "approved", "", "page").unwrap_err();
        assert!(e.contains("superseded by refit 2"), "{e}");
        assert_eq!(lines(), before);
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(1)
        );
        // Sent back: judged already.
        verdict(&run, &r2.line.id, "sent_back", "the seam", "chat").unwrap();
        let before = lines();
        let e = verdict(&run, &r2.line.id, "approved", "", "page").unwrap_err();
        assert!(e.contains("sent back already"), "{e}");
        assert_eq!(lines(), before);
        // The pose unapproved since the round was put.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let new3 = d.path().join("refit-c.png");
        std::fs::write(&new3, png(4)).unwrap();
        let r3 = put(&run, &art, "Y02", &f(&new3), "").unwrap();
        record(&run, "Y02", "guest", None);
        let before = lines();
        let e = verdict(&run, &r3.line.id, "approved", "", "page").unwrap_err();
        assert!(e.contains("no longer approved"), "{e}");
        assert_eq!(lines(), before);
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(1)
        );
    }

    /// GitHub issue 247: `gp theme pending say` checks everything before
    /// it writes anything: a refit round it can't put, or a refit round a
    /// send-back covers that no longer waits, leaves the verdicts given
    /// with it unwritten.
    #[test]
    fn say_checks_refit_rounds_before_it_writes_a_verdict() {
        let d = tempfile::tempdir().unwrap();
        let (run, art, new) = made_up(d.path());
        let paths = gp_evidence::Paths {
            home: d.path().to_owned(),
            store: d.path().join("store"),
            roms: d.path().join("roms"),
        };
        let verdicts = crate::theme_verdicts::path(&run);
        // A refit with no theme folder to fit into, beside an approval.
        let refit = [
            "Y02".to_owned(),
            format!("sprites/guest-a.png={}", new.display()),
        ];
        let Err(e) = crate::theme_verdicts::say(
            &paths,
            "agame",
            "alook",
            Some(&run),
            None,
            &["Y01".to_owned()],
            &[],
            &[],
            &[],
            (&refit, None),
            None,
        ) else {
            panic!("said with a refit it can't put");
        };
        let e = e.to_string();
        assert!(e.contains("no refit round was put"), "{e}");
        assert!(!verdicts.exists(), "a verdict was written: {e}");
        assert!(!path(&run).exists());
        // A round put, then its pose unapproved: a send-back of the pose
        // covers the round, which no longer waits, so nothing is written.
        put(
            &run,
            &art,
            "Y02",
            &[("sprites/guest-a.png".to_owned(), new)],
            "",
        )
        .unwrap();
        record(&run, "Y02", "guest", None);
        made(&run, "Y02", 5000);
        let before = std::fs::read_to_string(path(&run)).unwrap();
        let e = crate::theme_verdicts::say_in(
            &run,
            None,
            &["Y01".to_owned()],
            &["Y02".to_owned(), "the seam".to_owned()],
            &[],
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("no longer approved"), "{e}");
        assert!(!verdicts.exists(), "a verdict was written: {e}");
        assert_eq!(std::fs::read_to_string(path(&run)).unwrap(), before);
    }

    /// The pending list carries a waiting round in its pose's character's
    /// group, counted and in words, old beside new; the owner's send-back
    /// in chat (`gp theme pending say --sent-back CELL`) covers it with
    /// their words; an approved round leaves the list for the judged strip
    /// and the agent's list of what to land.
    #[test]
    fn the_pending_list_carries_a_refit_round() {
        use crate::theme_pending::{list, text, to_json, verdicts_text};
        let d = tempfile::tempdir().unwrap();
        let (run, art, new) = made_up(d.path());
        let r = put(
            &run,
            &art,
            "Y02",
            &[("sprites/guest-a.png".to_owned(), new)],
            "the left half cut again",
        )
        .unwrap();
        let p = list(&run, None);
        let g = p.groups.iter().find(|g| g.name == "guest").unwrap();
        assert_eq!(g.refits.len(), 1);
        assert_eq!(g.refits[0].label, "Y02 REFIT 1");
        assert_eq!(to_json(&p, "agame", "alook")["counts"]["refits"], 1);
        let t = text(&p, "agame", "alook");
        let c = &r.line.files[0];
        let head = t
            .lines()
            .find(|l| l.starts_with("  Y02 REFIT 1: "))
            .unwrap();
        assert!(
            head.starts_with("  Y02 REFIT 1: its approved picture fitted again, old beside new, ")
                && head.ends_with(" (the agent: \"the left half cut again\")"),
            "{t}"
        );
        assert!(
            t.contains(&format!(
                "    sprites/guest-a.png  old {}  new {}\n",
                pose::sha12(&c.old),
                pose::sha12(&c.new)
            )),
            "{t}"
        );

        // Sent back in chat: kept with the words, waiting on the agent.
        crate::theme_verdicts::say_in(
            &run,
            None,
            &[],
            &["Y02".into(), "the seam shows".into()],
            &[],
            None,
        )
        .unwrap();
        let p = list(&run, None);
        let g = p.groups.iter().find(|g| g.name == "guest").unwrap();
        let back = g.refits[0].sent_back.as_ref().unwrap();
        assert_eq!(
            (back.words.as_str(), back.by.as_str()),
            ("the seam shows", "chat")
        );
        assert_eq!(to_json(&p, "agame", "alook")["counts"]["refits"], 0);
        assert_eq!(
            p.verdicts()["sent_back"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["what"] == "refit")
                .count(),
            1
        );

        // A newer round, approved: judged, and named for the agent to land.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let again = d.path().join("again.png");
        std::fs::write(&again, png(5)).unwrap();
        let r2 = put(
            &run,
            &art,
            "Y02",
            &[("sprites/guest-a.png".to_owned(), again)],
            "",
        )
        .unwrap();
        verdict(&run, &r2.line.id, "approved", "", "page").unwrap();
        let p = list(&run, None);
        let g = p.groups.iter().find(|g| g.name == "guest").unwrap();
        assert!(g.refits.is_empty());
        assert!(
            g.judged
                .iter()
                .any(|j| j.what == "refit" && j.label == "Y02 REFIT 2")
        );
        let vt = verdicts_text(&p, "agame", "alook");
        assert!(
            vt.contains("refits approved, written into the theme in the home (1):"),
            "{vt}"
        );
    }
}
