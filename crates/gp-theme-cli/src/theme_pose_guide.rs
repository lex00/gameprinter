//! `gp theme pose guide GAME THEME CELL` (GitHub issue 203): richer guides
//! for a pose's call than its flat outline, computed from its original
//! frame (gp_theme::guide): `@lines`, the lines where its colour regions
//! meet, and `@parts`, each part (a colour of the sprite) in a flat colour
//! of its own.
//!
//! Without `--write` it is a dry run: it prints the call the pose's next
//! GENERATE would make with the guides (its references and its prompt
//! with the guides' sentence) and writes the two guide pictures to look
//! at (`-o DIR`, else the pose's folder in the run as
//! `poses/CELL/guide-lines.png` and `guide-parts.png`). It changes no
//! record. With `--write` the guides go into the run's `refs` folder and
//! onto the pose's references as extra pictures (`lines=`, `parts=`), and
//! the sentence onto the pose's own words, so the pose editor's GENERATE
//! sends them. No call is made here.
//!
//! The guides are the original's art redrawn, so they stay in the home's
//! run like `@orig` and `@outline`: never in a repo. The reference rule
//! (`gp_mcp::pose::REFERENCE_RULE`) is unchanged: more references than the
//! rule's are no breach of it, and `gp theme pose make` sends no guide
//! until a trial shows they help.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Args;
use gp_mcp::pose;
use gp_theme::guide;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;

/// The words a call with the guides sends about them.
pub(crate) const SENTENCE: &str = "@lines shows where the figure's colour regions meet inside its outline: keep each part's edges on those lines. @parts shows each part of the figure in a flat colour of its own: keep every part in its place and no part outside its region.";

/// The tags the guides are sent under.
pub(crate) const TAGS: [&str; 2] = ["lines", "parts"];

#[derive(Args)]
pub struct GuideArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme (its run folder is $GP_HOME/work/theme-runs/GAME/THEME).
    pub theme: String,
    /// The pose: a cell of the theme's sheet (R01).
    pub cell: String,
    /// The run folder (default: the home's run of the theme).
    #[arg(long, value_name = "DIR")]
    pub run: Option<PathBuf>,
    /// Where a dry run writes the guide pictures to look at (default: the
    /// pose's folder in the run).
    #[arg(short = 'o', long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Put the guides on the pose: its references and its words. Without
    /// it, a dry run.
    #[arg(long)]
    pub write: bool,
}

/// The two guide pictures of an original frame.
pub(crate) fn guides(original: &Rgba) -> [Rgba; 2] {
    [guide::inner_lines(original), guide::parts_picture(original)]
}

/// The file names the guides take in the run's `refs` folder.
fn ref_names(cell: &str) -> [String; 2] {
    TAGS.map(|t| format!("guide-{t}-{}.png", pose::safe(cell)))
}

/// The pose's references file with the guides on as extra pictures,
/// every other setting kept.
pub(crate) fn refs_with_guides(had: &Value, cell: &str) -> Value {
    let mut v = if had.is_object() {
        had.clone()
    } else if had.is_array() {
        json!({"poses": had})
    } else {
        json!({})
    };
    let names = ref_names(cell);
    let mut extra: Vec<String> = v["extra"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str().map(str::to_owned))
        .filter(|e| !TAGS.iter().any(|t| e.starts_with(&format!("{t}="))))
        .collect();
    for (t, n) in TAGS.iter().zip(&names) {
        extra.push(format!("{t}={n}"));
    }
    v["extra"] = json!(extra);
    v
}

/// The pose's words with the guides' sentence added to its own extra
/// words, once.
pub(crate) fn extra_with_sentence(had: &str) -> String {
    if had.contains(SENTENCE) {
        had.to_owned()
    } else {
        format!("{had} {SENTENCE}").trim().to_owned()
    }
}

pub fn run(a: &GuideArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
    let run = a
        .run
        .clone()
        .unwrap_or_else(|| pose::run_dir(&paths.home, &a.game, &a.theme));
    let cell = &a.cell;
    let orig_file = pose::original_path(&run, cell);
    let original = Rgba::load(&orig_file).map_err(|e| {
        anyhow::anyhow!(
            "{cell}: no original frame to make guides from ({e}); gp theme generate --enhance makes it"
        )
    })?;
    let [lines, parts] = guides(&original);
    let n_parts = guide::parts(&original).len();
    let record = pose::read(&run, cell);
    if a.write && record.as_ref().is_some_and(|r| r.approved) {
        bail!("{cell} is approved, so locked: UNLOCK it before its next call takes guides");
    }
    // The references the next GENERATE sends, with the guides.
    let mut sent = crate::theme_pose_editor::pose_sent_set(&run, cell, None);
    for t in TAGS {
        if !sent.iter().any(|s| s == t) {
            sent.push(t.to_owned());
        }
    }
    let prompt = record
        .as_ref()
        .map(|r| match (gp_mcp::layers::read(&run), r.layers.clone()) {
            (Some(l), Some(mut p)) => {
                p.extra = extra_with_sentence(&p.extra);
                gp_mcp::layers::compose(&l, &p, &sent).text
            }
            _ => format!("{} {SENTENCE}", r.prompt).trim().to_owned(),
        });
    let mut text = String::new();
    let wrote: Vec<PathBuf>;
    if a.write {
        let refs = run.join("refs");
        std::fs::create_dir_all(&refs)?;
        let names = ref_names(cell);
        let files = [refs.join(&names[0]), refs.join(&names[1])];
        std::fs::write(&files[0], lines.png())?;
        std::fs::write(&files[1], parts.png())?;
        let rp = pose::refs_path(&run, cell);
        let had: Value = std::fs::read_to_string(&rp)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        std::fs::write(&rp, serde_json::to_string(&refs_with_guides(&had, cell))?)?;
        let mut own_extra = String::new();
        if let Some(r) = &record {
            own_extra = r
                .layers
                .as_ref()
                .map(|p| p.extra.clone())
                .unwrap_or_default();
        }
        if gp_mcp::layers::read(&run).is_some() {
            gp_mcp::layers::set_own(
                &run,
                cell,
                &gp_mcp::layers::Own {
                    extra: Some(extra_with_sentence(&own_extra)),
                    ..gp_mcp::layers::Own::default()
                },
            )
            .map_err(anyhow::Error::msg)?;
        } else {
            text.push_str("The theme has no prompt layers: the sentence is not written; add it to the pose's words.\n");
        }
        wrote = vec![files[0].clone(), files[1].clone(), rp];
        text.push_str(&format!(
            "{cell}: its next GENERATE sends @lines and @parts ({n_parts} parts), and its words say what they are.\n"
        ));
    } else {
        let dir = a
            .out
            .clone()
            .unwrap_or_else(|| run.join("poses").join(pose::safe(cell)));
        std::fs::create_dir_all(&dir)?;
        let files = [dir.join("guide-lines.png"), dir.join("guide-parts.png")];
        std::fs::write(&files[0], lines.png())?;
        std::fs::write(&files[1], parts.png())?;
        wrote = files.to_vec();
        text.push_str(&format!(
            "dry run: {cell}'s next call with the guides ({n_parts} parts) would send {}\n",
            sent.iter()
                .map(|t| format!("@{t}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if let Some(p) = &prompt {
            text.push_str(&format!("prompt:\n{p}\n"));
        }
        text.push_str(&format!(
            "the guide pictures it would send: {} and {}\nNothing of the pose was changed and no call was made. --write puts the guides on the pose; its GENERATE then makes one paid call.\n",
            files[0].display(),
            files[1].display()
        ));
    }
    Ok(Outcome::ok(
        json!({"cell": cell, "sends": sent, "prompt": prompt, "parts": n_parts,
            "pictures": wrote, "write": a.write, "rule": pose::REFERENCE_RULE}),
        text.trim_end().to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guides_go_on_as_extra_pictures_once_and_keep_every_other_setting() {
        let had = json!({"look": "R09", "outline": true, "extra": ["face=f.png", "lines=old.png"]});
        let v = refs_with_guides(&had, "R07");
        assert_eq!(v["look"], "R09");
        assert_eq!(v["outline"], true);
        assert_eq!(
            v["extra"],
            json!([
                "face=f.png",
                "lines=guide-lines-R07.png",
                "parts=guide-parts-R07.png"
            ])
        );
        assert_eq!(
            refs_with_guides(&v, "R07"),
            v,
            "a second write changes nothing"
        );
        let bare = refs_with_guides(&json!(["R01"]), "R07");
        assert_eq!(bare["poses"], json!(["R01"]));
    }

    #[test]
    fn the_sentence_is_added_once() {
        let once = extra_with_sentence("He holds a mug.");
        assert!(once.starts_with("He holds a mug. @lines"));
        assert_eq!(extra_with_sentence(&once), once);
        assert_eq!(extra_with_sentence(""), SENTENCE);
    }

    /// A dry run writes the two guide pictures to look at and changes no
    /// record; a pose with no original is refused.
    #[test]
    fn a_dry_run_shows_the_guides_and_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let run = pose::run_dir(&home, "agame", "alook");
        let paths = crate::test_paths(&home);
        let args = |write| GuideArgs {
            game: "agame".into(),
            theme: "alook".into(),
            cell: "Y01".into(),
            run: Some(run.clone()),
            out: Some(d.path().join("show")),
            write,
        };
        let Err(e) = run_guides(&args(false), &paths) else {
            panic!("a pose with no original is refused");
        };
        assert!(e.to_string().contains("no original frame"), "{e}");
        let mut o = Rgba::new(8, 12);
        for p in &mut o.pixels {
            *p = [255, 0, 255, 255];
        }
        for y in 2..10 {
            for x in 2..6 {
                o.set(
                    x,
                    y,
                    if y < 6 {
                        [200, 30, 30, 255]
                    } else {
                        [30, 30, 200, 255]
                    },
                );
            }
        }
        std::fs::create_dir_all(pose::original_path(&run, "Y01").parent().unwrap()).unwrap();
        std::fs::write(pose::original_path(&run, "Y01"), o.png()).unwrap();
        let out = run_guides(&args(false), &paths).unwrap();
        assert_eq!(out.json["parts"], 2);
        assert!(
            out.json["sends"]
                .as_array()
                .unwrap()
                .contains(&json!("parts"))
        );
        assert!(d.path().join("show/guide-lines.png").is_file());
        assert!(d.path().join("show/guide-parts.png").is_file());
        assert!(!pose::refs_path(&run, "Y01").exists(), "no record changed");
        assert!(out.text.contains("no call was made"), "{}", out.text);
    }

    fn run_guides(a: &GuideArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
        run(a, paths)
    }
}
