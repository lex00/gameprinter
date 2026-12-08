//! The owner's verdicts on a theme's pictures, kept as they are given:
//! `RUN/verdicts.jsonl` in the theme's run folder, beside its ledger, one
//! line a verdict, only ever added to (GitHub issue 240, its second slice;
//! docs/theme-kit.md, "Approvals given in words").
//!
//! A verdict is given on the pending page (APPROVE, SEND BACK, APPROVE
//! ALL SHOWN; `by: "page"`) or in chat, entered by the agent with `gp
//! theme pending say` (`by: "chat"`); an approval the owner takes off is
//! entered with `gp theme pose unapprove` (`kind: "unapproved"`, `by:
//! "chat"`). A line:
//!
//! ```json
//! {"at_ms":1796760100000,"kind":"approved","cell":"FL01","pictures":[{"sha256":"<64 hex>","round":2}],"by":"page"}
//! {"at_ms":1796760200000,"kind":"sent_back","cell":"FL01","pictures":[{"sha256":"<64 hex>","round":1},{"sha256":"<64 hex>","round":2}],"words":"a weird target in his mouth","by":"page"}
//! {"at_ms":1796770000000,"kind":"unapproved","cell":"W02","pictures":[{"sha256":"<64 hex>","round":15}],"words":"the earlier picture reads better","by":"chat"}
//! ```
//!
//! `kind` is `approved`, `sent_back` or `unapproved` (an approval taken
//! off: its one picture is the one that was approved, and `words` are
//! why); a pose's line has `cell`, an
//! element's `element`; `pictures` are the pictures the verdict covers by
//! their full sha256 and round (an approval one, a send-back each round
//! that waited); `words` are the owner's own, when there are any;
//! `not_written` is what the approval's fit said it left (GitHub issue
//! 239). The pose and element records stay the truth of what the theme
//! draws: an approval from the page is entered by the approve route
//! before its line is written, one from chat by `gp theme pose approve`.
//! A line holds no picture; its `patch` is a path in the home, which a
//! copy for a repo leaves out.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_mcp::pose;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;

/// The file in the run folder.
pub(crate) const FILE: &str = "verdicts.jsonl";

/// What the owner said of the pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Approved,
    SentBack,
    /// The owner took a pose's approval off; the pending list shows its
    /// picture as sent back, with no APPROVE.
    Unapproved,
}

/// One picture a verdict covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Picture {
    pub sha256: String,
    pub round: u32,
}

/// One line of the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Verdict {
    pub at_ms: u64,
    pub kind: Kind,
    /// The pose's cell; empty for an element's verdict.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cell: String,
    /// The element's id; empty for a pose's verdict.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub element: String,
    pub pictures: Vec<Picture>,
    /// The owner's own words, as they gave them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// Where it was given: `page` or `chat`.
    pub by: String,
    /// The pictures of the pose the approval's fit named and left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_written: Vec<Value>,
    /// The games-repo patch the approve route's card wrote for it (the
    /// card holds the theme's earlier cards not run yet), when it made one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub patch: String,
}

impl Verdict {
    /// Whether it covers the picture `sha`.
    pub(crate) fn covers(&self, sha: &str) -> bool {
        self.pictures.iter().any(|p| p.sha256 == sha)
    }

    /// The cell or the element it is of.
    pub(crate) fn of(&self) -> &str {
        if self.cell.is_empty() {
            &self.element
        } else {
            &self.cell
        }
    }
}

/// The file of a run folder.
pub(crate) fn path(run: &Path) -> PathBuf {
    run.join(FILE)
}

/// Every verdict of a run folder, oldest first; a line that can't be read
/// is passed over.
pub(crate) fn read(run: &Path) -> Vec<Verdict> {
    std::fs::read_to_string(path(run))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds a verdict at the end of the file, made when it is not there.
pub(crate) fn append(run: &Path, v: &Verdict) -> Result<()> {
    std::fs::create_dir_all(run).with_context(|| format!("making {}", run.display()))?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(run))
        .with_context(|| format!("opening {}", path(run).display()))?;
    writeln!(f, "{}", serde_json::to_string(v)?)
        .with_context(|| format!("writing {}", path(run).display()))?;
    Ok(())
}

/// What a press on the pending page approves, checked against the run as
/// it is now: the picture is still a candidate of the pose and was not
/// pruned, and the pose was not approved since the page was drawn with
/// another picture than the one the page showed approved (`seen`, none
/// for a pose not approved then). Gives the candidate's round.
pub(crate) fn may_approve(
    run: &Path,
    cell: &str,
    sha: &str,
    seen: Option<&str>,
) -> Result<u32, String> {
    let short = pose::sha12(sha);
    let cands = pose::candidates(run, cell);
    let Some(c) = cands.iter().find(|c| c.sha256 == sha) else {
        return Err(format!(
            "{cell}: the picture {short} is no longer one of its candidates, so nothing was approved. The page shows the pose as it is now."
        ));
    };
    if c.pruned {
        return Err(format!(
            "{cell} R{}: its picture was pruned, so nothing was approved.",
            c.round
        ));
    }
    if let Some(r) = pose::read(run, cell).filter(|r| r.approved) {
        if r.picked == sha {
            return Err(format!(
                "{cell} R{} is approved already; nothing was changed.",
                c.round
            ));
        }
        if seen != Some(r.picked.as_str()) {
            let round = cands
                .iter()
                .find(|x| x.sha256 == r.picked)
                .map_or(String::new(), |x| format!(" (R{})", x.round));
            return Err(format!(
                "{cell} was approved meanwhile with another picture{round}, so R{} was not approved. The page shows the pose as it is now.",
                c.round
            ));
        }
    }
    Ok(c.round)
}

/// The pictures `shas` of a pose, each a candidate, with their rounds.
fn pose_pictures(run: &Path, cell: &str, shas: &[String]) -> Result<Vec<Picture>, String> {
    let cands = pose::candidates(run, cell);
    shas.iter()
        .map(|s| {
            cands
                .iter()
                .find(|c| &c.sha256 == s)
                .map(|c| Picture {
                    sha256: c.sha256.clone(),
                    round: c.round,
                })
                .ok_or_else(|| format!("{cell} has no candidate {}", pose::sha12(s)))
        })
        .collect()
}

/// The same for an element's pictures.
fn element_pictures(src: &Path, id: &str, shas: &[String]) -> Result<Vec<Picture>, String> {
    let cands = gp_mcp::element::candidates(src, id);
    shas.iter()
        .map(|s| {
            cands
                .iter()
                .find(|c| &c.sha256 == s)
                .map(|c| Picture {
                    sha256: c.sha256.clone(),
                    round: c.round,
                })
                .ok_or_else(|| format!("{id} has no candidate {}", pose::sha12(s)))
        })
        .collect()
}

/// A send-back: the words, required, and each picture it covers, every
/// one a candidate of the pose (`cell`) or of the element (`element`,
/// read in `src`). The line written.
pub(crate) fn send_back(
    run: &Path,
    src: Option<&Path>,
    cell: Option<&str>,
    element: Option<&str>,
    shas: &[String],
    words: &str,
    by: &str,
) -> Result<Verdict, String> {
    let words = words.trim();
    if words.is_empty() {
        return Err("say what is wrong, in your words: a send-back keeps them".to_owned());
    }
    if shas.is_empty() {
        return Err("a send-back names the pictures it covers".to_owned());
    }
    let (cell, element, pictures) = match (cell, element, src) {
        (Some(c), None, _) => (c, "", pose_pictures(run, c, shas)?),
        (None, Some(e), Some(src)) => ("", e, element_pictures(src, e, shas)?),
        (None, Some(e), None) => {
            return Err(format!(
                "{e}: no games checkout was found, so its candidates can't be read"
            ));
        }
        _ => return Err("a send-back names a pose (cell) or an element".to_owned()),
    };
    let v = Verdict {
        at_ms: gp_mcp::asks::now_ms(),
        kind: Kind::SentBack,
        cell: cell.to_owned(),
        element: element.to_owned(),
        pictures,
        words: words.to_owned(),
        by: by.to_owned(),
        not_written: Vec::new(),
        patch: String::new(),
    };
    append(run, &v).map_err(|e| format!("{e:#}"))?;
    Ok(v)
}

/// An approval entered by a route, kept as the owner's verdict.
pub(crate) fn approved(
    cell: &str,
    element: &str,
    sha: &str,
    round: u32,
    words: &str,
    by: &str,
    not_written: Vec<Value>,
) -> Verdict {
    Verdict {
        at_ms: gp_mcp::asks::now_ms(),
        kind: Kind::Approved,
        cell: cell.to_owned(),
        element: element.to_owned(),
        pictures: vec![Picture {
            sha256: sha.to_owned(),
            round,
        }],
        words: words.trim().to_owned(),
        by: by.to_owned(),
        not_written,
        patch: String::new(),
    }
}

/// `gp theme pending say`: the owner's verdicts given in chat, written as
/// the page writes its own, with `by: "chat"`. An approval is entered
/// with `gp theme pose approve` all the same; this keeps the word.
pub(crate) fn say(
    paths: &gp_evidence::Paths,
    game: &str,
    theme: &str,
    run: Option<&PathBuf>,
    approved: &[String],
    sent_back: &[String],
    words: Option<&str>,
) -> Result<Outcome> {
    let run = run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    let lines = say_in(&run, approved, sent_back, words)?;
    let mut t = String::new();
    for v in &lines {
        let rounds = v
            .pictures
            .iter()
            .map(|p| format!("R{}", p.round))
            .collect::<Vec<_>>()
            .join(", ");
        match v.kind {
            Kind::Approved => t.push_str(&format!(
                "kept: {} {rounds} approved, in chat{}\n",
                v.cell,
                if v.words.is_empty() {
                    String::new()
                } else {
                    format!(": \"{}\"", v.words)
                }
            )),
            Kind::SentBack => t.push_str(&format!(
                "kept: {} {rounds} sent back, in chat: \"{}\"\n",
                v.cell, v.words
            )),
            Kind::Unapproved => t.push_str(&format!(
                "kept: {} {rounds} approval taken off, in chat: \"{}\"\n",
                v.cell, v.words
            )),
        }
    }
    if lines.iter().any(|v| v.kind == Kind::Approved) {
        t.push_str("An approval is entered with gp theme pose approve GAME THEME CELL=SHA (--land --commit); this kept the owner's word only.\n");
    }
    t.push_str(&format!("in {}\n", path(&run).display()));
    Ok(Outcome::ok(
        json!({"verdicts": lines, "file": path(&run)}),
        t,
    ))
}

/// The lines `say` writes, each checked before any is written: every
/// `CELL` or `CELL=SHAPREFIX` names one candidate (as gp theme pose
/// approve resolves it), and every send-back's cell has rounds waiting
/// (the pending list's, each covered).
pub(crate) fn say_in(
    run: &Path,
    approved: &[String],
    sent_back: &[String],
    words: Option<&str>,
) -> Result<Vec<Verdict>> {
    if approved.is_empty() && sent_back.is_empty() {
        bail!("say a verdict: --approved CELL=SHAPREFIX or --sent-back CELL \"WORDS\"");
    }
    let mut out = Vec::new();
    match crate::theme_pose_approve::picks(run, approved) {
        Ok(picks) => {
            for p in picks {
                out.push(approved_line(&p.cell, &p.sha256, p.round, words));
            }
        }
        Err(problems) => bail!("nothing was kept:\n  {}", problems.join("\n  ")),
    }
    let pending = crate::theme_pending::list(run, None);
    for pair in sent_back.chunks(2) {
        let [cell, w] = pair else {
            bail!("--sent-back takes a cell and the owner's words");
        };
        if w.trim().is_empty() {
            bail!("{cell}: say the owner's words with --sent-back {cell} \"WORDS\"");
        }
        let Some(p) = pending
            .groups
            .iter()
            .flat_map(|g| &g.poses)
            .find(|p| &p.cell == cell)
        else {
            bail!(
                "{cell} has no round waiting for the owner's verdict, so there is nothing to send back"
            );
        };
        out.push(Verdict {
            at_ms: gp_mcp::asks::now_ms(),
            kind: Kind::SentBack,
            cell: cell.clone(),
            element: String::new(),
            pictures: p
                .items
                .iter()
                .map(|i| Picture {
                    sha256: i.sha256.clone(),
                    round: i.round,
                })
                .collect(),
            words: w.trim().to_owned(),
            by: "chat".to_owned(),
            not_written: Vec::new(),
            patch: String::new(),
        });
    }
    for v in &out {
        append(run, v)?;
    }
    Ok(out)
}

fn approved_line(cell: &str, sha: &str, round: u32, words: Option<&str>) -> Verdict {
    approved(
        cell,
        "",
        sha,
        round,
        words.unwrap_or_default(),
        "chat",
        Vec::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_pending::tests::{made, record};

    /// A line is written whole and read back; a line that can't be read
    /// is passed over.
    #[test]
    fn a_verdict_is_added_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        let v = approved("Y01", "", &"a".repeat(64), 2, "", "page", Vec::new());
        append(&run, &v).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(path(&run))
            .unwrap()
            .write_all(b"not a line\n")
            .unwrap();
        let line = std::fs::read_to_string(path(&run)).unwrap();
        let first: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
        assert_eq!(first["kind"], "approved");
        assert_eq!(first["cell"], "Y01");
        assert_eq!(
            first["pictures"],
            json!([{"sha256": "a".repeat(64), "round": 2}])
        );
        assert_eq!(first["by"], "page");
        assert!(first.get("words").is_none() && first.get("element").is_none());
        assert_eq!(read(&run), vec![v]);
    }

    /// A press approves only a picture still a candidate of its pose, and
    /// only when the pose was not approved since with another picture.
    #[test]
    fn a_stale_press_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        record(&run, "Y01", "guest", None);
        let r1 = made(&run, "Y01", 1000);
        let r2 = made(&run, "Y01", 2000);
        assert_eq!(may_approve(&run, "Y01", &r2, None), Ok(2));
        let e = may_approve(&run, "Y01", &"f".repeat(64), None).unwrap_err();
        assert!(e.contains("no longer one of its candidates"), "{e}");
        // Approved meanwhile with R1: R2 is refused, unless the page saw
        // R1 approved (a remake), and R1 again is approved already.
        record(&run, "Y01", "guest", Some((&r1, 3000)));
        let e = may_approve(&run, "Y01", &r2, None).unwrap_err();
        assert!(
            e.contains("approved meanwhile with another picture (R1)"),
            "{e}"
        );
        assert_eq!(may_approve(&run, "Y01", &r2, Some(&r1)), Ok(2));
        let e = may_approve(&run, "Y01", &r1, Some(&r1)).unwrap_err();
        assert!(e.contains("approved already"), "{e}");
    }

    /// `say` keeps a chat approval and a chat send-back of every waiting
    /// round, and refuses before writing anything when a target is wrong.
    #[test]
    fn say_keeps_chat_verdicts_as_the_page_does() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        record(&run, "Y01", "guest", None);
        let r1 = made(&run, "Y01", 1000);
        let r2 = made(&run, "Y01", 2000);
        record(&run, "Y02", "guest", None);
        let y2 = made(&run, "Y02", 1500);
        let e = say_in(&run, &["Y09".into()], &[], None).unwrap_err();
        assert!(e.to_string().contains("Y09 has no candidate"), "{e}");
        let e = say_in(&run, &[], &["Y02".into(), " ".into()], None).unwrap_err();
        assert!(e.to_string().contains("say the owner's words"), "{e}");
        assert!(read(&run).is_empty(), "nothing is written on a refusal");

        let lines = say_in(
            &run,
            &[format!("Y02={}", &y2[..8])],
            &["Y01".into(), "his hat is wrong".into()],
            Some("Y02 is good"),
        )
        .unwrap();
        assert_eq!(read(&run), lines);
        assert_eq!(lines[0].kind, Kind::Approved);
        assert_eq!(
            lines[0].pictures,
            [Picture {
                sha256: y2,
                round: 1
            }]
        );
        assert_eq!(
            (lines[0].by.as_str(), lines[0].words.as_str()),
            ("chat", "Y02 is good")
        );
        assert_eq!(lines[1].kind, Kind::SentBack);
        assert_eq!(
            lines[1].pictures,
            [
                Picture {
                    sha256: r1,
                    round: 1
                },
                Picture {
                    sha256: r2,
                    round: 2
                }
            ]
        );
        assert_eq!(lines[1].words, "his hat is wrong");
    }
}
