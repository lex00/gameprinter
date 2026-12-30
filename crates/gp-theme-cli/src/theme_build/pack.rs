//! `gp theme build GAME THEME --pack` (GitHub issue 448): each pose
//! sequence's pictures in one file, for a page to read with one request.
//!
//! A routine's actor has a clip of some 118 pictures for each move, and a
//! turn of nine actors was 531 requests at half the pictures a second:
//! from a host 40 ms away over six connections they came later than the
//! turn they were for. A pack is the sequence's picture files as they are,
//! one after another, behind a list of their names, so nothing is made
//! again and each picture stays in the theme for every other reader. The
//! page reads a sequence's pack in place of its pictures
//! (`scripts/web/page/theme-files.js`, `unpack`); art.txt names it with
//! `#+ pack ENTITY NAME FILE`, and `--check` holds it to its pictures.
//!
//! The file: `gp-pack 1` and a line feed; the count, 4 bytes, low byte
//! first; for each picture its name's length (2 bytes), its name as
//! art.txt has it, and its size (4 bytes); then the pictures' bytes in
//! that order.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context as _, Result, anyhow};
use gp_present::art::ArtRules;
use gp_theme_records::build::Stream;
use serde_json::json;

use super::{BuildArgs, Folders};
use crate::Outcome;

/// A pack's first bytes.
pub(super) const MAGIC: &[u8] = b"gp-pack 1\n";

/// The files as one pack.
pub(super) fn packed(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend((files.len() as u32).to_le_bytes());
    for (name, bytes) in files {
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((bytes.len() as u32).to_le_bytes());
    }
    for (_, bytes) in files {
        out.extend(bytes);
    }
    out
}

/// A sequence's pack as art.txt's lines make it: where it is kept and the
/// pictures it holds, each once in the lines' order.
struct Pack {
    entity: String,
    name: String,
    file: String,
    pictures: Vec<String>,
}

/// The pack of each sequence the rules have `#+ play` lines for: at the
/// file its `#+ pack` line names, else `art/packs/ENTITY.NAME.pack`.
fn packs(rules: &ArtRules) -> Vec<Pack> {
    let mut out: Vec<Pack> = Vec::new();
    for r in &rules.plays {
        let at = out
            .iter()
            .position(|p| p.entity == r.entity && p.name == r.name);
        let at = at.unwrap_or_else(|| {
            let named = (rules.packs.iter())
                .find(|p| p.entity == r.entity && p.name == r.name)
                .map(|p| p.file.clone());
            out.push(Pack {
                entity: r.entity.clone(),
                name: r.name.clone(),
                file: named.unwrap_or_else(|| format!("art/packs/{}.{}.pack", r.entity, r.name)),
                pictures: Vec::new(),
            });
            out.len() - 1
        });
        if !out[at].pictures.contains(&r.art.art) {
            out[at].pictures.push(r.art.art.clone());
        }
    }
    out
}

fn made(dir: &Path, p: &Pack) -> Result<Vec<u8>> {
    let files: Vec<(String, Vec<u8>)> = (p.pictures.iter())
        .map(|f| Ok((f.clone(), fs::read(dir.join(f)).with_context(|| f.clone())?)))
        .collect::<Result<_>>()?;
    Ok(packed(&files))
}

/// What is wrong with the packs art.txt names: one that is missing, that
/// names a sequence with no `#+ play` line, or that is not its pictures.
pub(super) fn problems(dir: &Path, art: &str, a: &BuildArgs) -> Vec<String> {
    let Ok(rules) = ArtRules::read(art) else {
        return Vec::new();
    };
    let all = packs(&rules);
    let mut out = Vec::new();
    for line in &rules.packs {
        let pack = (all.iter()).find(|p| p.entity == line.entity && p.name == line.name);
        let Some(pack) = pack else {
            out.push(format!(
                "art.txt names the pack {} of {} {}, a sequence it has no `#+ play` line for",
                line.file, line.entity, line.name
            ));
            continue;
        };
        let same =
            made(dir, pack).is_ok_and(|m| fs::read(dir.join(&pack.file)).is_ok_and(|h| h == m));
        if !same {
            out.push(format!(
                "{} is not the pictures of {} {} (gp theme build {} {} --pack --write makes it again)",
                pack.file, pack.entity, pack.name, a.game, a.theme
            ));
        }
    }
    out
}

pub(super) fn run(a: &BuildArgs, f: &Folders) -> Result<Outcome> {
    let at = format!("{}/{}", a.game, a.theme);
    let art_file = f.dir.join(Stream::Art.file());
    let art = fs::read_to_string(&art_file).with_context(|| art_file.display().to_string())?;
    let rules = ArtRules::read(&art).map_err(|e| anyhow!("art.txt: {e}"))?;
    let all = packs(&rules);
    let mut text = format!(
        "{at}: {} {} of {} pictures{}",
        if a.write { "wrote" } else { "would write" },
        if all.len() == 1 {
            "1 pack".to_owned()
        } else {
            format!("{} packs", all.len())
        },
        all.iter().map(|p| p.pictures.len()).sum::<usize>(),
        if a.write { "" } else { " (give --write)" }
    );
    let (mut lines, mut list) = (Vec::new(), Vec::new());
    for p in &all {
        let bytes = made(&f.dir, p)?;
        let _ = write!(
            text,
            "\n  {}: {} pictures, {:.1} KB",
            p.file,
            p.pictures.len(),
            bytes.len() as f64 / 1024.0
        );
        list.push(json!({"file": p.file, "entity": p.entity, "name": p.name, "pictures": p.pictures.len(), "bytes": bytes.len()}));
        if a.write {
            let to = f.dir.join(&p.file);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).with_context(|| d.display().to_string())?;
            }
            fs::write(&to, bytes).with_context(|| to.display().to_string())?;
        }
        let named = (rules.packs.iter()).any(|l| l.entity == p.entity && l.name == p.name);
        if !named {
            lines.push(format!("#+ pack {} {} {}", p.entity, p.name, p.file));
        }
    }
    // The lines that name them, at art.txt's end: `--take --write` takes
    // them onto the records of a theme built from them.
    if !lines.is_empty() {
        let _ = write!(
            text,
            "\n  {} art.txt {}:",
            if a.write { "added to" } else { "would add to" },
            if lines.len() == 1 {
                "1 line".to_owned()
            } else {
                format!("{} lines", lines.len())
            }
        );
        for l in &lines {
            let _ = write!(text, "\n    {l}");
        }
        if a.write {
            let mut new = art.clone();
            if !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(&lines.join("\n"));
            new.push('\n');
            fs::write(&art_file, new).with_context(|| art_file.display().to_string())?;
        }
    }
    Ok(Outcome::ok(
        json!({"theme": at, "written": a.write, "packs": list, "lines": lines}),
        text,
    ))
}
