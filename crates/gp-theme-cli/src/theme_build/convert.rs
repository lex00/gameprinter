//! `gp theme build GAME THEME --convert webp|png` (GitHub issue 379): the
//! pictures a theme's art.txt draws written again in the other format, and
//! each one's name changed where art.txt and the theme's records say it.
//!
//! Whole-frame photos as PNG are too large for a browser (docs/theme-kit.md,
//! "A picture's format"). A WebP here is lossy with its alpha kept exactly,
//! so a picture is made again from a PNG only: one that is already a lossy
//! WebP would lose twice, and is refused. A picture whose hash a record
//! keeps (an element's outputs) is left, for the hash is of the file as it
//! was written. So is one the run's records keep: a clip made from a still
//! names the theme's picture of it by that hash, and for a still with no
//! approved candidate that file is the only lossless copy of what a call
//! was sent.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_mcp::{layers, pose};
use gp_theme::pix::{self, Rgba};
use gp_theme_records::build::Stream;
use gp_theme_records::element::sha_of;
use serde_json::json;

use super::{BuildArgs, Folders, load};
use crate::Outcome;

/// One picture made again.
struct Made {
    file: String,
    to: String,
    before: usize,
    bytes: Vec<u8>,
}

/// The text records that may name a picture: the theme's source folder but
/// its run (a run's ledger and candidates are history).
fn records(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut all: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    for p in all {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "pose-run") {
                records(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "toml") {
            out.push(p);
        }
    }
}

/// The text of the run's records, which keep a picture by its hash and
/// are never written again: its poses' records, their candidates and its
/// ledger.
fn run_records(run: &Path) -> String {
    let poses = fs::read_dir(run.join("poses"))
        .into_iter()
        .flatten()
        .flatten();
    std::iter::once(pose::ledger_file(run))
        .chain(poses.map(|e| e.path()))
        .filter(|p| p.is_file())
        .filter_map(|p| fs::read_to_string(p).ok())
        .collect()
}

/// `text` with the file name `from` now `to`, wherever it stands whole.
fn renamed(text: &str, from: &str, to: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || "_-./".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(from) {
        let whole = !rest[..i].ends_with(part) && !rest[i + from.len()..].starts_with(part);
        out.push_str(&rest[..i]);
        out.push_str(if whole { to } else { from });
        rest = &rest[i + from.len()..];
    }
    out + rest
}

fn kb(n: usize) -> String {
    format!("{:.1} KB", n as f64 / 1024.0)
}

pub(super) fn run(a: &BuildArgs, f: &Folders, format: &str) -> Result<Outcome> {
    let at = format!("{}/{}", a.game, a.theme);
    let theme = layers::theme_of(&pose::source_run(&f.src));
    let quality = a.quality.unwrap_or_else(|| theme.picture_quality());
    let art_file = f.dir.join(Stream::Art.file());
    let art = fs::read_to_string(&art_file).with_context(|| art_file.display().to_string())?;
    let rules = gp_present::art::ArtRules::read(&art).map_err(|e| anyhow!("art.txt: {e}"))?;
    let mut texts: Vec<(PathBuf, String)> = Vec::new();
    let mut files = Vec::new();
    records(&f.src, &mut files);
    for p in files {
        if let Ok(t) = fs::read_to_string(&p) {
            texts.push((p, t));
        }
    }
    let mut names: Vec<String> = rules.files();
    names.sort();
    names.dedup();
    let run = run_records(&pose::source_run(&f.src));
    let (mut made, mut left, mut lossy) = (Vec::new(), Vec::new(), Vec::new());
    for file in names.into_iter().filter(|n| pix::names_picture(n)) {
        let Ok(bytes) = fs::read(f.dir.join(&file)) else {
            continue;
        };
        let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
        let to = format!("{stem}.{format}");
        let is = if Rgba::is_webp(&bytes) { "webp" } else { "png" };
        if Rgba::is_lossy(&bytes) {
            lossy.push(file);
            continue;
        }
        if is == format && to == file {
            continue;
        }
        let sha = sha_of(&bytes);
        if texts.iter().any(|(_, t)| t.contains(&sha)) {
            left.push(format!(
                "{file}: a record keeps its hash, which is of the file as it was written"
            ));
            continue;
        }
        if run.contains(&sha) {
            left.push(format!(
                "{file}: the run's records keep its hash: a clip was made from it, and holds to the file as it was sent"
            ));
            continue;
        }
        let img = Rgba::read(&bytes).map_err(|e| anyhow!("{file}: {e}"))?;
        let out = layers::encoded(&img, format, quality).map_err(anyhow::Error::msg)?;
        made.push(Made {
            file,
            to,
            before: bytes.len(),
            bytes: out,
        });
    }
    // A lossy picture is never the source of another.
    if !lossy.is_empty() && (format == "png" || made.is_empty()) {
        bail!(
            "{at}: {} already a lossy WebP ({}{}): made again from it a picture would lose twice, and as a PNG it would be larger and no better. Convert from the PNG it was made from",
            if lossy.len() == 1 {
                "1 picture is".to_owned()
            } else {
                format!("{} pictures are", lossy.len())
            },
            lossy[..lossy.len().min(3)].join(", "),
            if lossy.len() > 3 { ", ..." } else { "" }
        );
    }
    left.extend(
        lossy
            .iter()
            .map(|l| format!("{l}: already a lossy WebP, never made again from itself")),
    );
    let mut changed: Vec<(PathBuf, String)> = Vec::new();
    for (p, t) in std::iter::once((art_file, art)).chain(texts) {
        let new = made
            .iter()
            .fold(t.clone(), |t, m| renamed(&t, &m.file, &m.to));
        if new != t {
            changed.push((p, new));
        }
    }
    let (before, after): (usize, usize) = made
        .iter()
        .fold((0, 0), |(b, n), m| (b + m.before, n + m.bytes.len()));
    if a.write {
        for m in &made {
            let to = f.dir.join(&m.to);
            fs::write(&to, &m.bytes).with_context(|| format!("writing {}", to.display()))?;
            if m.to != m.file {
                fs::remove_file(f.dir.join(&m.file))?;
            }
        }
        for (p, t) in &changed {
            fs::write(p, t).with_context(|| format!("writing {}", p.display()))?;
        }
    }
    let said = match format {
        "webp" => format!("WebP at quality {quality}"),
        _ => "PNG".to_owned(),
    };
    let mut text = format!(
        "{at}: {} {} of its pictures as {said}, {} to {}{}",
        if a.write { "wrote" } else { "would write" },
        made.len(),
        kb(before),
        kb(after),
        if a.write || made.is_empty() {
            ""
        } else {
            " (give --write)"
        }
    );
    for m in &made {
        let _ = write!(
            text,
            "\n  {} {} to {} {}",
            m.file,
            kb(m.before),
            m.to,
            kb(m.bytes.len())
        );
    }
    for l in &left {
        let _ = write!(text, "\n  left {l}");
    }
    for (p, _) in &changed {
        let _ = write!(
            text,
            "\n  {} {}",
            if a.write {
                "renamed them in"
            } else {
                "would rename them in"
            },
            p.display()
        );
    }
    // What the records make must still be the theme's art.txt.
    if a.write
        && let Some(built) = load(&f.src)?.built(Stream::Art)?
        && fs::read_to_string(f.dir.join(Stream::Art.file())).is_ok_and(|have| have != built)
    {
        let _ = write!(
            text,
            "\n  art.txt is not what the records make now: gp theme build {} {} --check says what",
            a.game, a.theme
        );
    }
    Ok(Outcome::ok(
        json!({
            "theme": at, "format": format, "quality": (format == "webp").then_some(quality),
            "written": a.write, "bytes_before": before, "bytes_after": after,
            "pictures": made.iter().map(|m| json!({"file": m.file, "to": m.to, "bytes_before": m.before, "bytes_after": m.bytes.len()})).collect::<Vec<_>>(),
            "left": left,
            "renamed_in": changed.iter().map(|(p, _)| p.display().to_string()).collect::<Vec<_>>(),
        }),
        text,
    ))
}
