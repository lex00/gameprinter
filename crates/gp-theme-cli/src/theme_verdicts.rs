//! The owner's verdicts on a theme's pictures, kept as they are given:
//! `RUN/verdicts.jsonl` in the theme's run folder, beside its ledger, one
//! line a verdict, only ever added to (GitHub issue 240, its second slice;
//! docs/theme-kit.md, "Approvals given in words").
//!
//! A verdict is given on the pending page (APPROVE and KEEP APPROVED;
//! `by: "page"`), with the pose editor's or the elements panel's APPROVE
//! (`by: "editor"`, GitHub issue 244), or in chat, entered by the agent
//! with `gp theme pending say` (`by: "chat"`); an approval the owner takes off is
//! entered with `gp theme pose unapprove` (`kind: "unapproved"`, `by:
//! "chat"`). A line:
//!
//! ```json
//! {"at_ms":1796760100000,"kind":"approved","cell":"FL01","pictures":[{"sha256":"<64 hex>","round":2}],"by":"page"}
//! {"at_ms":1796760200000,"kind":"sent_back","cell":"FL01","pictures":[{"sha256":"<64 hex>","round":1},{"sha256":"<64 hex>","round":2}],"words":"a weird target in his mouth","by":"page"}
//! {"at_ms":1796770000000,"kind":"unapproved","cell":"W02","pictures":[{"sha256":"<64 hex>","round":15}],"words":"the earlier picture reads better","by":"chat"}
//! {"at_ms":1796780000000,"kind":"kept_approved","element":"keg","pictures":[{"sha256":"<64 hex>","round":2}],"kept":{"sha256":"<64 hex>","round":1},"by":"page"}
//! ```
//!
//! `kind` is `approved`, `sent_back`, `unapproved` (an approval taken
//! off: its one picture is the one that was approved, and `words` are
//! why) or `kept_approved` (the owner kept what is approved over rounds
//! made since: `pictures` are the rounds turned down and `kept` the
//! approved picture; see [`keep_approved`]); a pose's line has `cell`, an
//! element's `element`; `pictures` are the pictures the verdict covers by
//! their full sha256 and round (an approval one, a send-back each round
//! that waited); `words` are the owner's own, when there are any;
//! `not_written` is what the approval's fit said it left (GitHub issue
//! 239). The pose and element records stay the truth of what the theme
//! draws: an approval from the page is entered by the approve route
//! before its line is written, one from chat by `gp theme pose approve`.
//! A line holds no picture; its `patch` is a path in the home, which a
//! copy for a repo leaves out.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_mcp::pose;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;

/// The file in the run folder.
pub const FILE: &str = "verdicts.jsonl";

/// What the owner said of the pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Approved,
    SentBack,
    /// The owner took a pose's approval off; the pending list shows its
    /// picture as sent back, with no APPROVE.
    Unapproved,
    /// The owner kept what is approved over the rounds made since its
    /// approval: those rounds no longer wait.
    KeptApproved,
    /// Never a line of the file: the owner rejected the pictures, a
    /// refuse verdict in the theme's source given on its own
    /// (`candidate_review`'s reject; GitHub issue 276), as
    /// [`read_with_rejections`] reads it.
    Rejected,
}

/// One picture a verdict covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub sha256: String,
    pub round: u32,
}

/// One line of the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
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
    /// Where it was given: `page`, `editor` or `chat`.
    pub by: String,
    /// The pictures of the pose the approval's fit named and left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_written: Vec<Value>,
    /// The games-repo patch the approve route's card wrote for it (the
    /// card holds the theme's earlier cards not run yet), when it made one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub patch: String,
    /// A `kept_approved` line only: the approved picture kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Picture>,
}

impl Verdict {
    /// Whether it covers the picture `sha`.
    pub(crate) fn covers(&self, sha: &str) -> bool {
        self.pictures.iter().any(|p| p.sha256 == sha)
    }

    /// The cell or the element it is of.
    pub fn of(&self) -> &str {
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
pub fn read(run: &Path) -> Vec<Verdict> {
    std::fs::read_to_string(path(run))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Every verdict of a run folder as [`read`] gives them, with the
/// owner's rejections kept in the theme's source (`src`,
/// `THEME-src/verdicts.jsonl`; gp_theme_records::verdict::rejections) as
/// `rejected` verdicts, all oldest first (GitHub issue 276). A rejection's
/// round is its candidate's when the verdict has none.
pub fn read_with_rejections(run: &Path, src: Option<&Path>) -> Vec<Verdict> {
    use gp_theme_records::verdict as one;
    let mut out = read(run);
    let Some(vs) = src.and_then(|s| one::read(s).ok()) else {
        return out;
    };
    let run_at = out.iter().map(|v| v.at_ms).collect();
    for r in one::rejections(&vs, &run_at) {
        let (cell, element) = match r.what.asset.split_once('/') {
            Some(("pose", c)) => (c, ""),
            Some(("element", e)) => ("", e),
            _ => continue,
        };
        let sha = &r.what.sha256;
        let round = r.round.or_else(|| {
            if cell.is_empty() {
                src.map(|s| gp_mcp::element::candidates(s, element))?
                    .iter()
                    .find(|c| &c.sha256 == sha)
                    .map(|c| c.round)
            } else {
                pose::candidates(run, cell)
                    .iter()
                    .find(|c| &c.sha256 == sha)
                    .map(|c| c.round)
            }
        });
        out.push(Verdict {
            at_ms: r.at_ms,
            kind: Kind::Rejected,
            cell: cell.to_owned(),
            element: element.to_owned(),
            pictures: vec![Picture {
                sha256: sha.clone(),
                round: round.unwrap_or(0),
            }],
            words: r.reason.clone(),
            by: r.given.clone(),
            not_written: Vec::new(),
            patch: String::new(),
            kept: None,
        });
    }
    out.sort_by_key(|v| v.at_ms);
    out
}

/// The owner's words on the newest round of a pose, where they sent it
/// back, rejected it or took its approval off: each verdict's words, the
/// oldest first. Empty when the newest round has none.
pub fn last_sent_back(run: &Path, src: Option<&Path>, cell: &str) -> Vec<String> {
    let Some(newest) = pose::candidates(run, cell)
        .into_iter()
        .filter(pose::Candidate::is_made)
        .max_by_key(|c| c.round)
    else {
        return Vec::new();
    };
    read_with_rejections(run, src)
        .iter()
        .filter(|v| v.cell == cell && v.covers(&newest.sha256))
        .filter(|v| matches!(v.kind, Kind::SentBack | Kind::Unapproved | Kind::Rejected))
        .map(|v| v.words.trim().to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Adds a verdict at the end of the file, made when it is not there, and
/// the same as the one verdict type (GitHub issue 209) in the theme's
/// source, `THEME-src/verdicts.jsonl`, when the run has one on this
/// machine (crate::theme_verdict::src_of_run).
pub fn append(run: &Path, v: &Verdict) -> Result<()> {
    append_line(run, serde_json::to_value(v)?)
}

/// Adds a line as it is, with the source's copy as [`append`] makes it.
fn append_line(run: &Path, line: Value) -> Result<()> {
    gp_evidence::jsonl::append_value(&path(run), &line)
        .with_context(|| format!("writing {}", path(run).display()))?;
    if let Some(src) = crate::theme_verdict::src_of_run(run) {
        gp_theme_records::verdict::append(&src, &gp_theme_records::verdict::of_run_line(&line))
            .map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

/// The picture the owner was shown before an approval they gave in chat,
/// and where it was shown (GitHub issue 247): a line's optional `shown`,
/// which a reader of the line that does not know it passes over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub sha256: String,
    pub round: u32,
    /// Where it was shown: `the pending page`, `chat`, a sheet's path.
    pub place: String,
}

/// Adds verdict `v` with what the owner was shown (`shown` on its line).
pub fn append_shown(run: &Path, v: &Verdict, shown: &Shown) -> Result<()> {
    let mut line = serde_json::to_value(v)?;
    line["shown"] = serde_json::to_value(shown)?;
    append_line(run, line)
}

/// Every verdict of a run folder whose line says what the owner was shown,
/// oldest first, with it.
pub fn shown_of(run: &Path) -> Vec<(Verdict, Shown)> {
    std::fs::read_to_string(path(run))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let line: Value = serde_json::from_str(l).ok()?;
            let shown: Shown = serde_json::from_value(line.get("shown")?.clone()).ok()?;
            Some((serde_json::from_value(line).ok()?, shown))
        })
        .collect()
}

/// What a press on the pending page approves, checked against the run as
/// it is now: the picture is still a candidate of the pose and was not
/// pruned, and the pose was not approved since the page was drawn with
/// another picture than the one the page showed approved (`seen`, none
/// for a pose not approved then). Gives the candidate's round.
pub fn may_approve(run: &Path, cell: &str, sha: &str, seen: Option<&str>) -> Result<u32, String> {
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

/// What a press on the pending page approves of an element, checked
/// against its record and candidates in the theme's source (`src`) as
/// they are now, as [`may_approve`] checks a pose's: the picture is still
/// a candidate, its record's steps built it (a candidate that can't be
/// built has no APPROVE on the page, and the press is refused all the
/// same), its kept picture is there, and the element was not approved
/// since the page was drawn with another picture than the one it showed
/// approved (`seen`). Gives the candidate's round.
pub fn may_approve_element(
    src: &Path,
    id: &str,
    sha: &str,
    seen: Option<&str>,
) -> Result<u32, String> {
    let short = pose::sha12(sha);
    let cands = gp_mcp::element::candidates(src, id);
    let Some(c) = cands.iter().find(|c| c.sha256 == sha) else {
        return Err(format!(
            "{id}: the picture {short} is no longer one of its candidates, so nothing was approved. The page shows the element as it is now."
        ));
    };
    let r = gp_mcp::element::read(src, id).map_err(|e| format!("{id}: {e}"))?;
    // A reason saved from steps since changed is not refused on: the
    // approval builds it from the steps as they are (GitHub issue 244).
    if gp_mcp::element::not_built_holds(src, &r, c) {
        return Err(format!(
            "{id} R{}: its record's steps can't build it ({}), so it can't be approved as it is, and nothing was approved.",
            c.round, c.not_built
        ));
    }
    if !gp_mcp::element::kept_path(src, sha).is_file() {
        return Err(format!(
            "{id} R{}: its picture is not kept in the theme's source, so nothing was approved.",
            c.round
        ));
    }
    if r.approved.is_some()
        && let gp_mcp::element::Source::Prompt(p) = &r.source
    {
        if p.result == sha {
            return Err(format!(
                "{id} R{} is approved already; nothing was changed.",
                c.round
            ));
        }
        if seen != Some(p.result.as_str()) {
            let round = cands
                .iter()
                .find(|x| x.sha256 == p.result)
                .map_or(String::new(), |x| format!(" (R{})", x.round));
            return Err(format!(
                "{id} was approved meanwhile with another picture{round}, so R{} was not approved. The page shows the element as it is now.",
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
pub fn send_back(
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
        kept: None,
    };
    append(run, &v).map_err(|e| format!("{e:#}"))?;
    Ok(v)
}

/// An approval entered by a route, kept as the owner's verdict.
pub fn approved(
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
        kept: None,
    }
}

/// `gp theme pending say`: the owner's verdicts given in chat, written as
/// the page writes its own, with `by: "chat"`. An approval is entered
/// with `gp theme pose approve` all the same; this keeps the word. A
/// `--keep-approved ID` is the owner's answer itself ([`keep_approved`]):
/// it writes the record's `[[turned_down]]` table as well as the line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn say(
    paths: &gp_evidence::Paths,
    game: &str,
    theme: &str,
    run: Option<&PathBuf>,
    src: Option<&PathBuf>,
    approved: &[String],
    sent_back: &[String],
    keep: &[String],
    notes: &[String],
    (refit, refit_why): (&[String], Option<&str>),
    words: Option<&str>,
) -> Result<Outcome> {
    let run = run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    let src = crate::theme_pose::src_of(game, theme, src);
    // The agent's notes are checked before anything is written, and kept
    // apart from the owner's verdicts (GitHub issue 247).
    let pairs: Vec<(String, String)> = notes
        .chunks(2)
        .filter_map(|p| match p {
            [t, n] => Some((t.clone(), n.clone())),
            _ => None,
        })
        .collect();
    let noted = crate::theme_pending::check_notes(&run, src.as_deref(), &pairs)
        .map_err(|e| anyhow::anyhow!("nothing was kept:\n  {e}"))?;
    // Refit rounds, each pose's files one round (GitHub issues 247, 253),
    // each checked before anything is written.
    let mut by_cell: Vec<(String, Vec<(String, PathBuf)>)> = Vec::new();
    for pair in refit.chunks(2) {
        let [cell, fp] = pair else {
            bail!("--refit takes a cell and FILE=PICTURE");
        };
        let Some((file, pic)) = fp.split_once('=') else {
            bail!("--refit {cell} {fp}: say FILE=PICTURE");
        };
        match by_cell.iter_mut().find(|(c, _)| c == cell) {
            Some((_, v)) => v.push((file.to_owned(), PathBuf::from(pic))),
            None => by_cell.push((cell.clone(), vec![(file.to_owned(), PathBuf::from(pic))])),
        }
    }
    let art = if by_cell.is_empty() {
        None
    } else {
        let Some(into) = crate::theme_pose_editor::approve_target(paths, game, theme).0 else {
            bail!(
                "{theme}: no theme folder of {game} in this home to fit into, so no refit round was put"
            );
        };
        let art = crate::theme_pose_editor::art_dir(&into);
        let problems: Vec<String> = by_cell
            .iter()
            .filter_map(|(cell, files)| {
                crate::theme_pending::refits::check_put(&run, &art, cell, files)
                    .err()
                    .map(|e| format!("{cell}: {e}"))
            })
            .collect();
        if !problems.is_empty() {
            bail!(
                "nothing was kept and no refit round was put:\n  {}",
                problems.join("\n  ")
            );
        }
        Some(art)
    };
    let verdicts_said = !(approved.is_empty() && sent_back.is_empty() && keep.is_empty());
    let (lines, mut wrote) = if !verdicts_said && (!noted.is_empty() || !refit.is_empty()) {
        (Vec::new(), Vec::new())
    } else {
        say_in(&run, src.as_deref(), approved, sent_back, keep, words)?
    };
    crate::theme_pending::write_notes(&run, &noted).map_err(anyhow::Error::msg)?;
    let mut t = String::new();
    if let Some(art) = &art {
        for (cell, files) in &by_cell {
            let r = crate::theme_pending::refits::put(
                &run,
                art,
                cell,
                files,
                refit_why.unwrap_or_default(),
            )
            .map_err(|e| anyhow::anyhow!("{cell}: no refit round was put:\n  {e}"))?;
            t.push_str(&format!(
                "{cell} REFIT {}: put on the pending list, old beside new ({} file{}); nothing in the theme changed\n",
                r.number,
                r.line.files.len(),
                if r.line.files.len() == 1 { "" } else { "s" }
            ));
        }
        wrote.push(crate::theme_pending::refits::path(&run));
    }
    for n in &noted {
        let label = format!("{}{} R{}", n.cell, n.element, n.round);
        if n.note.is_empty() {
            t.push_str(&format!("{label}: the agent's note taken off\n"));
        } else {
            t.push_str(&format!("{label}: the agent's note kept: \"{}\"\n", n.note));
        }
    }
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
            Kind::KeptApproved => t.push_str(&kept_words(v)),
            // Never a line `gp theme pending say` keeps.
            Kind::Rejected => t.push_str(&format!(
                "kept: {} {rounds} rejected: \"{}\"\n",
                v.cell, v.words
            )),
        }
    }
    for w in &wrote {
        t.push_str(&format!("wrote {}\n", w.display()));
    }
    if lines.iter().any(|v| v.kind == Kind::Approved) {
        t.push_str("An approval is entered with gp theme pose approve GAME THEME CELL=SHA (--land --commit); this kept the owner's word only.\n");
    }
    if lines.iter().any(|v| v.kind == Kind::KeptApproved) {
        t.push_str("Nothing was approved and no picture of the theme changed. A record written in the games checkout waits there to be committed.\n");
    }
    if lines.is_empty() {
        t.push_str(&format!(
            "in {}\n",
            crate::theme_pending::notes_path(&run).display()
        ));
    } else {
        t.push_str(&format!("in {}\n", path(&run).display()));
    }
    Ok(Outcome::ok(
        json!({"verdicts": lines, "notes": noted, "file": path(&run), "wrote": wrote}),
        t,
    ))
}

/// A `kept_approved` line in words.
pub(crate) fn kept_words(v: &Verdict) -> String {
    let rounds = v
        .pictures
        .iter()
        .map(|p| format!("R{} ({})", p.round, pose::sha12(&p.sha256)))
        .collect::<Vec<_>>()
        .join(", ");
    let kept = v.kept.as_ref().map_or(String::new(), |k| {
        format!(" R{} ({})", k.round, pose::sha12(&k.sha256))
    });
    let by = match v.by.as_str() {
        "page" => "on the page",
        "chat" => "in chat",
        "editor" => "in the editor",
        _ => "",
    };
    format!(
        "kept: {} approved{kept} kept, {by}; turned down {rounds}{}\n",
        v.of(),
        if v.words.is_empty() {
            String::new()
        } else {
            format!(": \"{}\"", v.words)
        }
    )
}

/// The lines `say` writes, each checked before any is written: every
/// `CELL` or `CELL=SHAPREFIX` names one candidate (as gp theme pose
/// approve resolves it), every send-back's cell has rounds waiting
/// (the pending list's, each covered), and every `--keep-approved` ID
/// is approved with rounds waiting. Gives the lines and the records
/// written for the keeps.
pub(crate) fn say_in(
    run: &Path,
    src: Option<&Path>,
    approved: &[String],
    sent_back: &[String],
    keep: &[String],
    words: Option<&str>,
) -> Result<(Vec<Verdict>, Vec<PathBuf>)> {
    if approved.is_empty() && sent_back.is_empty() && keep.is_empty() {
        bail!(
            "say a verdict: --approved CELL=SHAPREFIX, --sent-back CELL \"WORDS\" or --keep-approved ID, or a note: --note TARGET \"NOTE\""
        );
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
    let pending = crate::theme_pending::list(run, src);
    // The refit rounds a send-back covers, written with the others.
    let mut refits_back: Vec<(String, String)> = Vec::new();
    for pair in sent_back.chunks(2) {
        let [cell, w] = pair else {
            bail!("--sent-back takes a cell and the owner's words");
        };
        if w.trim().is_empty() {
            bail!("{cell}: say the owner's words with --sent-back {cell} \"WORDS\"");
        }
        // A refit round of the pose waiting, not sent back yet (GitHub
        // issue 253): the send-back covers it too.
        let refit = pending
            .groups
            .iter()
            .flat_map(|g| &g.refits)
            .filter(|r| &r.cell == cell && r.sent_back.is_none())
            .map(|r| r.id.clone())
            .collect::<Vec<_>>();
        refits_back.extend(refit.iter().map(|id| (id.clone(), w.trim().to_owned())));
        let Some(p) = pending
            .groups
            .iter()
            .flat_map(|g| &g.poses)
            .find(|p| &p.cell == cell)
        else {
            if !refit.is_empty() {
                continue;
            }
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
            kept: None,
        });
    }
    // Every keep and every refit round sent back is checked before
    // anything is written.
    let mut keeps = Vec::new();
    let mut problems = Vec::new();
    for (id, w) in &refits_back {
        if let Err(e) = crate::theme_pending::refits::check(run, id, "sent_back", w) {
            problems.push(e);
        }
    }
    for (n, id) in keep.iter().enumerate() {
        if keep[..n].contains(id) {
            problems.push(format!("{id} is named twice"));
            continue;
        }
        match keeping(run, src, &pending, id, None, None) {
            Ok(k) => keeps.push(k),
            Err(e) => problems.push(e),
        }
    }
    if !problems.is_empty() {
        bail!("nothing was kept:\n  {}", problems.join("\n  "));
    }
    let mut wrote = Vec::new();
    for k in keeps {
        let (v, files) = k
            .write(run, src, words.unwrap_or_default(), "chat")
            .map_err(anyhow::Error::msg)?;
        wrote.extend(files);
        // Its line is written below with the others.
        out.push(v);
    }
    for v in &out {
        append(run, v)?;
    }
    for (id, w) in &refits_back {
        crate::theme_pending::refits::verdict(run, id, "sent_back", w, "chat")
            .map_err(anyhow::Error::msg)?;
    }
    if !refits_back.is_empty() {
        wrote.push(crate::theme_pending::refits::path(run));
    }
    Ok((out, wrote))
}

/// A `--keep-approved` or KEEP APPROVED checked against the run as it is:
/// what it keeps and what it turns down, not written yet.
#[derive(Debug, Clone)]
pub(crate) struct Keeping {
    /// The pose's cell, or the element's id.
    pub of: String,
    pub element: bool,
    pub kept: Picture,
    pub pictures: Vec<Picture>,
}

/// What a keep of `id` would keep and turn down: the pose or element must
/// be approved, with rounds made since its approval waiting on the
/// pending list (`pending`). `shown` are the pictures the page showed
/// (each must still wait; none: every round waiting), and `seen` the
/// approved picture the page showed, which must still be the approved
/// one.
pub(crate) fn keeping(
    run: &Path,
    src: Option<&Path>,
    pending: &crate::theme_pending::Pending,
    id: &str,
    shown: Option<&[String]>,
    seen: Option<&str>,
) -> Result<Keeping, String> {
    use crate::theme_pending::Why;
    let found = pending.groups.iter().find_map(|g| {
        g.poses
            .iter()
            .find(|p| p.cell == id)
            .map(|p| (false, p.why, &p.approved, &p.items))
            .or_else(|| {
                g.elements
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| (true, e.why, &e.approved, &e.items))
            })
    });
    let not_approved = || format!("{id} is not approved, so there is no approval to keep");
    let nothing = || {
        format!(
            "{id}: no round made since its approval waits for a verdict, so there is nothing to turn down"
        )
    };
    let Some((element, why, approved, items)) = found else {
        if let Some(r) = pose::read(run, id) {
            return Err(if r.approved {
                nothing()
            } else {
                not_approved()
            });
        }
        if let Some(r) = src.and_then(|s| gp_mcp::element::read(s, id).ok()) {
            return Err(if r.approved.is_some() {
                nothing()
            } else {
                not_approved()
            });
        }
        return Err(format!(
            "{id} is no pose or element of this theme{}",
            if src.is_none() {
                " (no games checkout was found, so no element was read)"
            } else {
                ""
            }
        ));
    };
    if why != Why::Remade {
        return Err(not_approved());
    }
    let Some(kept_sha) = approved.as_ref().and_then(|a| a.sha256.clone()) else {
        return Err(format!(
            "{id}: its record names no approved picture, so there is nothing to keep it by"
        ));
    };
    if let Some(s) = seen
        && s != kept_sha
    {
        return Err(format!(
            "{id} was approved meanwhile with another picture, so nothing was turned down. The page shows it as it is now."
        ));
    }
    let pictures: Vec<Picture> = match shown {
        None => items
            .iter()
            .map(|i| Picture {
                sha256: i.sha256.clone(),
                round: i.round,
            })
            .collect(),
        Some(shas) => {
            let mut out = Vec::new();
            for s in shas {
                let Some(i) = items.iter().find(|i| &i.sha256 == s) else {
                    return Err(format!(
                        "{id}: the picture {} no longer waits, so nothing was turned down. The page shows it as it is now.",
                        pose::sha12(s)
                    ));
                };
                if !out.iter().any(|p: &Picture| &p.sha256 == s) {
                    out.push(Picture {
                        sha256: i.sha256.clone(),
                        round: i.round,
                    });
                }
            }
            out
        }
    };
    if pictures.is_empty() {
        return Err(nothing());
    }
    Ok(Keeping {
        of: id.to_owned(),
        element,
        kept: Picture {
            sha256: kept_sha,
            round: approved.as_ref().and_then(|a| a.round).unwrap_or(0),
        },
        pictures,
    })
}

impl Keeping {
    /// Writes the decision: a `[[turned_down]]` table in the pose's
    /// record in the run (in a linked run, the source's), and in the
    /// source's copy of the pose run when that record is approved with the
    /// same picture; for an element, in its record in the games checkout.
    /// Gives the verdict line to append and the files written.
    pub(crate) fn write(
        &self,
        run: &Path,
        src: Option<&Path>,
        words: &str,
        by: &str,
    ) -> Result<(Verdict, Vec<PathBuf>), String> {
        let at_ms = gp_mcp::asks::now_ms();
        let t = pose::TurnedDown {
            by: "owner".to_owned(),
            given: by.to_owned(),
            at: gp_cli_kit::dates::date_of_days((at_ms / 1000 / 86_400) as i64),
            at_ms,
            words: words.trim().to_owned(),
            kept: self.kept.sha256.clone(),
            pictures: self.pictures.iter().map(|p| p.sha256.clone()).collect(),
        };
        let mut wrote = Vec::new();
        if self.element {
            let Some(src) = src else {
                return Err(format!(
                    "{}: no games checkout was found, so its record can't be written",
                    self.of
                ));
            };
            let f = gp_mcp::element::record_path(src, &self.of);
            let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            let new = gp_mcp::element::turn_down_text(&text, &t)
                .map_err(|e| format!("{}: {e}", f.display()))?;
            std::fs::write(&f, new).map_err(|e| format!("writing {}: {e}", f.display()))?;
            wrote.push(f);
        } else {
            let Some(mut r) = pose::read(run, &self.of) else {
                return Err(format!("{}: the run keeps no record of it", self.of));
            };
            r.turned_down.push(t.clone());
            pose::write(run, &r)?;
            let home = pose::record_path(run, &self.of);
            wrote.push(home.clone());
            // The source's copy of the pose run, when it is another file
            // and has the same approval: the decision holds on another
            // machine once the games checkout is committed.
            if let Some(s) = src.map(pose::source_run) {
                let there = pose::record_path(&s, &self.of);
                let same = home
                    .canonicalize()
                    .ok()
                    .is_some_and(|h| there.canonicalize().ok() == Some(h));
                if !same
                    && let Some(mut x) = pose::read(&s, &self.of)
                    && x.approved
                    && x.picked == self.kept.sha256
                {
                    x.turned_down.push(t);
                    pose::write(&s, &x)?;
                    wrote.push(there);
                }
            }
        }
        let v = Verdict {
            at_ms,
            kind: Kind::KeptApproved,
            cell: if self.element {
                String::new()
            } else {
                self.of.clone()
            },
            element: if self.element {
                self.of.clone()
            } else {
                String::new()
            },
            pictures: self.pictures.clone(),
            words: words.trim().to_owned(),
            by: by.to_owned(),
            not_written: Vec::new(),
            patch: String::new(),
            kept: Some(self.kept.clone()),
        };
        Ok((v, wrote))
    }
}

/// KEEP APPROVED from the pending page: the keep checked against the run
/// as it is now, with the pictures the page showed and the approved
/// picture it showed, then written with its line.
pub fn keep_from_page(
    run: &Path,
    src: Option<&Path>,
    id: &str,
    shown: &[String],
    seen: Option<&str>,
    words: &str,
) -> Result<(Verdict, Vec<PathBuf>), String> {
    if shown.is_empty() {
        return Err(format!("{id}: the press names no picture to turn down"));
    }
    let pending = crate::theme_pending::list(run, src);
    let k = keeping(run, src, &pending, id, Some(shown), seen)?;
    let (v, wrote) = k.write(run, src, words, "page")?;
    append(run, &v).map_err(|e| format!("{e:#}"))?;
    Ok((v, wrote))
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
    use std::io::Write as _;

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
        let e = say_in(&run, None, &["Y09".into()], &[], &[], None).unwrap_err();
        assert!(e.to_string().contains("Y09 has no candidate"), "{e}");
        let e = say_in(&run, None, &[], &["Y02".into(), " ".into()], &[], None).unwrap_err();
        assert!(e.to_string().contains("say the owner's words"), "{e}");
        assert!(read(&run).is_empty(), "nothing is written on a refusal");

        let (lines, _) = say_in(
            &run,
            None,
            &[format!("Y02={}", &y2[..8])],
            &["Y01".into(), "his hat is wrong".into()],
            &[],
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

    /// `--keep-approved`: a pose and an element approved with rounds made
    /// since keep what is approved; the rounds are named by sha256 in the
    /// line and in the records' `[[turned_down]]`, the source's copy of the
    /// pose gets it when it has the same approval, nothing is approved and
    /// no other byte of the element's record changes. Refused with nothing
    /// written: no such id, not approved, nothing waiting, named twice.
    #[test]
    fn keep_approved_turns_down_the_rounds_made_since() {
        use crate::theme_pending::{list, tests::made_up};
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        // The source keeps a copy of Y02's record with the same approval.
        let y02 = pose::read(&run, "Y02").unwrap();
        pose::write(&pose::source_run(&src), &y02).unwrap();
        let keg = gp_mcp::element::record_path(&src, "keg");
        let keg_before = std::fs::read_to_string(&keg).unwrap();

        for (ids, want) in [
            (
                vec!["nothing"],
                "nothing is no pose or element of this theme",
            ),
            (
                vec!["Y01"],
                "Y01 is not approved, so there is no approval to keep",
            ),
            (vec!["sign"], "sign is not approved"),
            (vec!["Y03"], "Y03: no round made since its approval waits"),
            (
                vec!["crate"],
                "crate: no round made since its approval waits",
            ),
            (vec!["keg", "keg"], "keg is named twice"),
        ] {
            let ids: Vec<String> = ids.into_iter().map(str::to_owned).collect();
            let e = say_in(&run, Some(&src), &[], &[], &ids, None).unwrap_err();
            assert!(e.to_string().contains(want), "{e}");
        }
        assert!(read(&run).is_empty(), "nothing is written on a refusal");
        assert_eq!(std::fs::read_to_string(&keg).unwrap(), keg_before);

        let r2 = pose::candidates(&run, "Y02")[1].sha256.clone();
        let (lines, wrote) = say_in(
            &run,
            Some(&src),
            &[],
            &[],
            &["Y02".into(), "keg".into()],
            Some("keep them"),
        )
        .unwrap();
        assert_eq!(read(&run), lines);
        let (y, k) = (&lines[0], &lines[1]);
        assert_eq!(
            (y.kind, y.cell.as_str(), y.by.as_str()),
            (Kind::KeptApproved, "Y02", "chat")
        );
        assert_eq!(
            y.pictures,
            [Picture {
                sha256: r2.clone(),
                round: 2
            }]
        );
        assert_eq!(
            y.kept,
            Some(Picture {
                sha256: y02.picked.clone(),
                round: 1
            })
        );
        assert_eq!((k.element.as_str(), k.words.as_str()), ("keg", "keep them"));
        assert_eq!(
            k.pictures,
            [Picture {
                sha256: "2".repeat(64),
                round: 2
            }]
        );
        assert_eq!(wrote.len(), 3, "{wrote:?}");

        // The pose stays approved with its picture, in the home and the
        // source, each with the table.
        for at in [run.clone(), pose::source_run(&src)] {
            let r = pose::read(&at, "Y02").unwrap();
            assert!(r.approved && r.picked == y02.picked);
            assert_eq!(r.turned_down.len(), 1);
            assert_eq!(r.turned_down[0].pictures, std::slice::from_ref(&r2));
            assert_eq!(r.turned_down[0].kept, y02.picked);
            assert_eq!(
                (
                    r.turned_down[0].by.as_str(),
                    r.turned_down[0].given.as_str()
                ),
                ("owner", "chat")
            );
        }
        // The element's record: the same text with the table at its end,
        // still approved.
        let now = std::fs::read_to_string(&keg).unwrap();
        assert!(
            now.starts_with(&keg_before),
            "no byte of the record changed"
        );
        assert!(
            now[keg_before.len()..].starts_with("\n[[turned_down]]\n"),
            "{now}"
        );
        let r = gp_mcp::element::read(&src, "keg").unwrap();
        assert!(r.approved.is_some());
        assert_eq!(r.turned_down[0].pictures, ["2".repeat(64)]);

        // Neither waits now; the strip says what was kept and turned down.
        let p = list(&run, Some(&src));
        assert!(
            p.groups
                .iter()
                .all(|g| g.poses.iter().all(|x| x.cell != "Y02"))
        );
        assert!(
            p.groups
                .iter()
                .all(|g| g.elements.iter().all(|x| x.id != "keg"))
        );
        let e = say_in(&run, Some(&src), &[], &[], &["keg".into()], None).unwrap_err();
        assert!(e.to_string().contains("nothing to turn down"), "{e}");
    }

    /// KEEP APPROVED from the page turns down only the rounds it showed,
    /// and is refused with nothing written when the approval changed or a
    /// round it showed no longer waits; a round made after it waits.
    #[test]
    fn a_stale_keep_from_the_page_is_refused() {
        use crate::theme_pending::{list, tests::made_up};
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let y02 = pose::read(&run, "Y02").unwrap();
        let r2 = pose::candidates(&run, "Y02")[1].sha256.clone();
        let e = keep_from_page(
            &run,
            Some(&src),
            "Y02",
            std::slice::from_ref(&r2),
            Some(&"f".repeat(64)),
            "",
        )
        .unwrap_err();
        assert!(e.contains("approved meanwhile with another picture"), "{e}");
        let e = keep_from_page(
            &run,
            Some(&src),
            "Y02",
            &["f".repeat(64)],
            Some(&y02.picked),
            "",
        )
        .unwrap_err();
        assert!(e.contains("no longer waits"), "{e}");
        let e = keep_from_page(&run, Some(&src), "Y02", &[], Some(&y02.picked), "").unwrap_err();
        assert!(e.contains("names no picture"), "{e}");
        assert!(read(&run).is_empty());
        assert!(pose::read(&run, "Y02").unwrap().turned_down.is_empty());

        // R3 is made while the page shows R2: the press turns down R2
        // alone, and R3 waits.
        let r3 = crate::theme_pending::tests::made(&run, "Y02", 4000);
        let (v, _) = keep_from_page(
            &run,
            Some(&src),
            "Y02",
            std::slice::from_ref(&r2),
            Some(&y02.picked),
            "",
        )
        .unwrap();
        assert_eq!((v.by.as_str(), v.pictures.len()), ("page", 1));
        let p = list(&run, Some(&src));
        let y = p
            .groups
            .iter()
            .flat_map(|g| &g.poses)
            .find(|x| x.cell == "Y02")
            .unwrap();
        assert_eq!(y.items.iter().map(|i| &i.sha256).collect::<Vec<_>>(), [&r3]);
        let judged: Vec<_> = p
            .groups
            .iter()
            .flat_map(|g| &g.judged)
            .filter(|j| j.kept)
            .collect();
        assert_eq!(judged.len(), 1);
        assert_eq!(judged[0].label, "Y02 R1");
        assert_eq!(
            judged[0].turned_down,
            [Picture {
                sha256: r2,
                round: 2
            }]
        );
    }
}
