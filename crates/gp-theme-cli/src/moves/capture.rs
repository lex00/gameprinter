//! A move from a motion-capture file (docs/moves.md, "A move from motion
//! capture"; GitHub issue 414). An FBX or BVH file holds motion alone.
//! Blender draws one take of it as a plain jointed figure from the
//! skeleton's joints, straight on, on a grey ground, and that video is the
//! move's. None of the file's own mesh is drawn.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::{ffmpeg, sha_of};

/// The script Blender runs.
const SCRIPT: &str = include_str!("capture.py");
/// The side of the square the figure is drawn in, in pixels.
pub(super) const SIZE: u32 = 960;
/// Where the Mac app keeps its program.
const MAC: &str = "/Applications/Blender.app/Contents/MacOS/Blender";

/// What a move drawn from a capture keeps of it, so it can be drawn again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Capture {
    /// The file as it was given, and its sha256.
    pub file: String,
    pub sha256: String,
    pub take: String,
    pub frames: u32,
    /// Frames a second of the video drawn.
    pub fps: f64,
}

/// One animation of a capture file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Take {
    pub name: String,
    pub frames: u32,
    pub fps: f64,
}

/// Whether a source is a motion-capture file, by its name.
pub(crate) fn is(source: &str) -> bool {
    Path::new(source)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fbx") || e.eq_ignore_ascii_case("bvh"))
}

/// The Blender to run: `GP_BLENDER`, else `blender` on the path, else the
/// Mac app's.
pub(crate) fn program() -> String {
    if let Ok(p) = std::env::var("GP_BLENDER")
        && !p.is_empty()
    {
        return p;
    }
    if !on_path("blender") && Path::new(MAC).is_file() {
        return MAC.to_owned();
    }
    "blender".to_owned()
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// Blender run on the script with `args`; the lines it says to gp, each
/// split at its tabs.
pub(super) fn run(program: &str, text: &str, args: &[&OsStr]) -> Result<Vec<Vec<String>>> {
    let dir = tempfile::tempdir()?;
    let script = dir.path().join("script.py");
    fs::write(&script, text)?;
    let o = Command::new(program)
        .args(["-b", "--factory-startup", "-P"])
        .arg(&script)
        .arg("--")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            anyhow!(
                "{program} can't be run ({e}): a motion-capture file is drawn with Blender. Install it (brew install --cask blender, or blender.org), or say where it is with GP_BLENDER"
            )
        })?;
    let out = String::from_utf8_lossy(&o.stdout);
    let said = said(&out);
    if let Some(e) = said.iter().find(|l| l[0] == "ERROR") {
        bail!("{}", e.get(1).map_or("Blender failed", String::as_str));
    }
    if !o.status.success() || said.is_empty() {
        let tail: Vec<&str> = out.lines().rev().take(6).collect();
        bail!(
            "Blender did not read the file: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
        );
    }
    Ok(said)
}

/// The lines of Blender's output that are for gp (`GP<tab>...`).
fn said(out: &str) -> Vec<Vec<String>> {
    out.lines()
        .filter_map(|l| l.strip_prefix("GP\t"))
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

fn takes_of(said: &[Vec<String>]) -> Vec<Take> {
    said.iter()
        .filter(|l| l[0] == "TAKE" && l.len() >= 4)
        .map(|l| Take {
            name: l[1].clone(),
            frames: l[2].parse().unwrap_or(0),
            fps: l[3].parse().unwrap_or(0.0),
        })
        .collect()
}

/// A capture file's takes.
pub(crate) fn takes(program: &str, file: &Path) -> Result<Vec<Take>> {
    let t = takes_of(&run(program, SCRIPT, &["list".as_ref(), file.as_os_str()])?);
    if t.is_empty() {
        bail!("{} holds no animation Blender can read", file.display());
    }
    Ok(t)
}

/// The take asked for, or the file's only one. A file of many with none
/// asked for is refused with their names and lengths.
pub(crate) fn pick<'a>(all: &'a [Take], asked: Option<&str>, file: &Path) -> Result<&'a Take> {
    let list = || {
        all.iter()
            .map(|t| {
                format!(
                    "  {} ({:.1} s)",
                    t.name,
                    f64::from(t.frames) / t.fps.max(1.0)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    match asked {
        Some(n) => all
            .iter()
            .find(|t| t.name == n)
            .ok_or_else(|| anyhow!("{} has no take {n}. Its takes:\n{}", file.display(), list())),
        None if all.len() == 1 => Ok(&all[0]),
        None => bail!(
            "{} holds {} takes: say one with --take NAME.\n{}",
            file.display(),
            all.len(),
            list()
        ),
    }
}

/// One take drawn into `into` as `source.mp4`, and what the record keeps.
pub(crate) fn draw(
    program: &str,
    file: &Path,
    take: &Take,
    into: &Path,
) -> Result<(PathBuf, Capture)> {
    let frames = into.join("frames");
    fs::create_dir_all(&frames)?;
    let size = SIZE.to_string();
    let said = run(
        program,
        SCRIPT,
        &[
            "draw".as_ref(),
            file.as_os_str(),
            take.name.as_ref(),
            frames.as_os_str(),
            size.as_ref(),
        ],
    )?;
    let drew = said
        .iter()
        .find(|l| l[0] == "DREW" && l.len() >= 3)
        .context("Blender drew no frame")?;
    let (n, fps): (u32, f64) = (drew[1].parse()?, drew[2].parse()?);
    let video = into.join("source.mp4");
    self::video(&frames, fps, &video)?;
    fs::remove_dir_all(&frames)?;
    let kept = Capture {
        file: file.display().to_string(),
        sha256: sha_of(file)?,
        take: take.name.clone(),
        frames: n,
        fps,
    };
    Ok((video, kept))
}

/// The frames of `frames` (`00001.png`...) as the video `to`.
pub(super) fn video(frames: &Path, fps: f64, to: &Path) -> Result<()> {
    let (rate, pattern) = (format!("{fps}"), frames.join("%05d.png"));
    ffmpeg(
        &[
            "-framerate".as_ref(),
            rate.as_ref(),
            "-i".as_ref(),
            pattern.as_os_str(),
            "-c:v".as_ref(),
            "libx264".as_ref(),
            "-pix_fmt".as_ref(),
            "yuv420p".as_ref(),
            "-crf".as_ref(),
            "14".as_ref(),
            to.as_os_str(),
        ],
        "make the figure's video",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_takes_are_read_and_one_of_many_must_be_named() {
        let all = takes_of(&said(
            "Blender 5.1\nGP\tTAKE\tjacks_loop\t264\t30\nnoise\nGP\tTAKE\tidle\t110\t30\n",
        ));
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].name.as_str(), all[0].frames), ("jacks_loop", 264));
        let f = Path::new("pack.fbx");
        assert_eq!(pick(&all, Some("idle"), f).unwrap().frames, 110);
        let e = pick(&all, None, f).err().unwrap().to_string();
        assert!(
            e.contains("--take NAME") && e.contains("jacks_loop (8.8 s)"),
            "{e}"
        );
        assert_eq!(pick(&all[..1], None, f).unwrap().name, "jacks_loop");
        let e = takes("blender-that-is-not-here", f)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("Install it (brew install --cask blender"), "{e}");
    }
}
