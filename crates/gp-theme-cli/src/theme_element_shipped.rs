//! `gp theme element adopt-shipped`: a whole theme adopted as it ships,
//! with one keep verdict (decision 16 of GitHub issue 170, issue 214). A
//! child of `theme_element`, whose inventory, naming and adopted records
//! it uses as `adopt` does.

use anyhow::{Result, anyhow, bail};
use serde_json::json;

use gp_mcp::element::{self, Record};

use super::{
    Adoption, BY_HASH, Folders, NONE, POSE, adopted_record, id_for, inventory, plural, short,
};
use crate::Outcome;

/// The files `adopt-shipped` takes: every picture with no record, and a
/// pose's picture too where the source folder keeps no pose run.
pub(super) fn takes(class: &str, pose_run: bool) -> bool {
    class == NONE || (class == POSE && !pose_run)
}

pub(super) fn adopt_shipped(f: &Folders, kept: &element::Kept, write: bool) -> Result<Outcome> {
    let wrong = kept.problems();
    if !wrong.is_empty() {
        bail!("{}", wrong.join("; "));
    }
    let inv = inventory(f, BY_HASH)?;
    let files: Vec<&str> = inv
        .entries
        .iter()
        .filter(|e| takes(e.class, inv.pose_run))
        .map(|e| e.file.as_str())
        .collect();
    if files.is_empty() {
        bail!("nothing to adopt: every picture art.txt draws has a record");
    }
    let exists = |id: &str| element::record_path(&f.src, id).exists();
    let mut records: Vec<Record> = Vec::new();
    for file in &files {
        let taken = |id: &str| exists(id) || records.iter().any(|r| r.id == id);
        let id = id_for(file, &taken)
            .ok_or_else(|| anyhow!("{file}: no free name for its record from the file's name"))?;
        let one = [(*file).to_owned()];
        let mut r = adopted_record(
            f,
            &inv,
            &Adoption {
                id: &id,
                files: &one,
                why: Some(element::Why::Lost),
                made_by: "",
                class: None,
                note: "",
            },
        )?;
        r.kept = Some(kept.clone());
        let wrong = element::problems(&r);
        if !wrong.is_empty() {
            bail!(
                "{id}: the record would have something wrong: {}",
                wrong.join("; ")
            );
        }
        records.push(r);
    }
    let mut text = String::new();
    for r in &records {
        if write {
            element::write(&f.src, r).map_err(|e| anyhow!("{e}"))?;
        }
        let o = &r.outputs[0];
        text.push_str(&format!(
            "{} {}: {} {}x{} {}\n",
            if write { "wrote" } else { "would write" },
            r.id,
            o.file,
            o.size[0],
            o.size[1],
            short(&o.sha256)
        ));
    }
    let n = plural(records.len(), "adopted record", "adopted records");
    text.push_str(&format!("kept as shipped {}\n", kept.words()));
    text.push_str(&if write {
        format!("{n} written to {}\n", element::dir(&f.src).display())
    } else {
        format!("{n} would be written; nothing was written: give --write\n")
    });
    Ok(Outcome::ok(
        json!({
            "src": f.src,
            "kept": kept,
            "pose_run": inv.pose_run,
            "records": records.iter().map(|r| json!({"id": r.id, "file": r.outputs[0].file})).collect::<Vec<_>>(),
            "written": write,
        }),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::takes;

    /// GitHub issue 214: a pose's picture is taken only where the source
    /// folder keeps no pose run; a picture with no record always.
    #[test]
    fn a_poses_picture_is_taken_only_with_no_pose_run() {
        assert!(takes("none", true));
        assert!(takes("none", false));
        assert!(takes("pose", false));
        assert!(!takes("pose", true));
        assert!(!takes("adopted", false));
    }
}
