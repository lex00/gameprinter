//! A clip's candidate as the pending page plays it (GitHub issue 379;
//! docs/theme-kit.md, the owner's review): the pictures of the take and
//! how long the game shows each, so the page draws them on a canvas with
//! its own clock, as the game does. Nothing is made into a video.
//!
//! | Route (`?look=THEME`) | What |
//! |---|---|
//! | `GET api/pending/clip/CELL/SHA` | The take: its `pictures`, each with its address and the game `frames` it is shown for; `clear`, whether they are the theme's own pictures with the ground cut; its `size` in game pixels; the `still` it started from; its `recipe` (what the candidate keeps of `move`, `style`, `rights`, `model`, `seconds`, `credits` and `dollars`); and its `videos` |
//! | `GET api/pending/clip/CELL/SHA/K.png` | The K-th picture, from 0: a PNG, or the theme's own WebP where it keeps its pictures so |
//! | `GET api/pending/clip/CELL/SHA/video.mp4`, `driver.mp4` | The video the model returned and the driver it was sent, as the run keeps them: for looking, not what an approval approves |
//!
//! A candidate is the take as one animated picture on the key colour
//! (`gp theme pose clip`'s film), which keeps each picture's time. The
//! pictures the game draws are the theme's `art/clips/CLIP/NN.png`, with
//! the ground cut. They are the take's while they still are that film's
//! frames over the key colour; an older take, whose pictures a newer one
//! replaced, is played from its film, on the key colour (`clear` false).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use super::http::Response;

/// The key colour a candidate's film is on (`gp theme pose clip`).
const KEY: [u8; 3] = [255, 0, 255];

/// A take: each picture as a PNG, or the theme's own WebP, with the game
/// frames it is shown for.
struct Take {
    pictures: Vec<(Vec<u8>, u64)>,
    clear: bool,
}

/// The take asked for last, by its run, cell and sha256: the page asks
/// for each of its pictures in turn.
static LAST: Mutex<Option<(String, Arc<Take>)>> = Mutex::new(None);

/// The frames of an animated PNG, each with the game frames (sixtieths of
/// a second) it is shown for; a still is one frame.
fn film(bytes: &[u8]) -> Option<Vec<(Rgba, u64)>> {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let n = r.info().animation_control().map_or(1, |a| a.num_frames);
    let mut out = Vec::new();
    for _ in 0..n {
        let mut buf = vec![0; r.output_buffer_size()?];
        let got = r.next_frame(&mut buf).ok()?;
        if (got.color_type, got.bit_depth) != (png::ColorType::Rgb, png::BitDepth::Eight) {
            return None;
        }
        let frames = r.info().frame_control().map_or(1, |f| {
            let den = if f.delay_den == 0 { 100 } else { f.delay_den };
            (u64::from(f.delay_num) * 60 / u64::from(den)).max(1)
        });
        let mut img = Rgba::new(got.width, got.height);
        for (p, c) in img.pixels.iter_mut().zip(buf.as_chunks::<3>().0) {
            *p = [c[0], c[1], c[2], 255];
        }
        out.push((img, frames));
    }
    Some(out)
}

/// How far a lossy picture (a theme's WebP) may be from the film's frame
/// it was made from and still be it: the mean over its pixels, of 255.
const LOSSY_MEAN: u64 = 6;

/// Whether `img` over the key colour is the film's `frame`: to the pixel,
/// or for a `lossy` picture near it on average.
fn is_frame(img: &Rgba, frame: &Rgba, lossy: bool) -> bool {
    if (img.width, img.height) != (frame.width, frame.height) {
        return false;
    }
    let apart = |p: &[u8; 4], f: &[u8; 4]| {
        let a = u32::from(p[3]);
        (0..3)
            .map(|k| {
                ((u32::from(p[k]) * a + u32::from(KEY[k]) * (255 - a)) / 255)
                    .abs_diff(u32::from(f[k]))
            })
            .max()
            .unwrap_or(0)
    };
    let mut each = img
        .pixels
        .iter()
        .zip(&frame.pixels)
        .map(|(p, f)| apart(p, f));
    if lossy {
        let sum: u64 = each.map(u64::from).sum();
        sum <= LOSSY_MEAN * img.pixels.len() as u64
    } else {
        each.all(|d| d == 0)
    }
}

/// The theme's pictures of the clip, `art/clips/CLIP/NN.png` or
/// `NN.webp`, when they are the film's frames.
fn own(theme: &Path, cell: &str, film: &[(Rgba, u64)]) -> Option<Vec<Vec<u8>>> {
    let name = cell.strip_prefix("clip-").filter(|n| super::name_ok(n))?;
    let dir = theme.join("art/clips").join(name);
    (1..=film.len())
        .zip(film)
        .map(|(k, (frame, _))| {
            let bytes = ["png", "webp"]
                .iter()
                .find_map(|e| std::fs::read(dir.join(format!("{k:02}.{e}"))).ok())?;
            is_frame(&Rgba::read(&bytes).ok()?, frame, Rgba::is_lossy(&bytes)).then_some(bytes)
        })
        .collect()
}

fn take(run: &Path, theme: Option<&Path>, cell: &str, sha: &str) -> Option<Arc<Take>> {
    let key = format!("{}:{cell}:{sha}", run.display());
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, t)) = last.as_ref().filter(|(k, _)| *k == key) {
        return Some(t.clone());
    }
    let film = film(&std::fs::read(pose::picture(run, cell, sha)).ok()?)?;
    let own = theme.and_then(|t| own(t, cell, &film));
    let clear = own.is_some();
    let pngs = own.unwrap_or_else(|| film.iter().map(|(img, _)| img.png()).collect());
    let t = Arc::new(Take {
        pictures: pngs.into_iter().zip(film.iter().map(|f| f.1)).collect(),
        clear,
    });
    *last = Some((key, t.clone()));
    Some(t)
}

/// The video a call returned and the driver it was sent, where the run
/// keeps them (`RUN/clips/CELL-TASK.mp4`, `.driver.mp4`).
fn video(run: &Path, cell: &str, task: &str, file: &str) -> Option<PathBuf> {
    let end = match file {
        "video.mp4" => "mp4",
        "driver.mp4" => "driver.mp4",
        _ => return None,
    };
    let f = run
        .join("clips")
        .join(format!("{}-{}.{end}", pose::safe(cell), pose::safe(task)));
    (!task.is_empty() && f.is_file()).then_some(f)
}

/// What the candidate keeps of the call that made its video: the fields
/// that are there.
fn recipe(c: &pose::Candidate) -> Value {
    let mut out = serde_json::Map::new();
    for k in ["move", "style", "rights", "seconds"] {
        if let Some(v) = c.settings.get(k).filter(|v| !v.is_empty()) {
            out.insert(k.to_owned(), json!(v));
        }
    }
    // A video given as a file was made by no model.
    if !c.task.is_empty() {
        out.insert("model".to_owned(), json!(c.model));
    }
    if c.credits > 0 {
        out.insert("credits".to_owned(), json!(c.credits));
        let dollars = f64::from(c.credits) * crate::theme_runway::DOLLARS_PER_CREDIT;
        out.insert("dollars".to_owned(), json!(format!("${dollars:.2}")));
    }
    Value::Object(out)
}

/// The routes under `api/pending/clip`: `rest` is `CELL/SHA` and what
/// follows; `q` is the page's `?look=THEME`.
pub(super) fn route(run: &Path, theme: Option<&Path>, rest: &[&str], q: &str) -> Response {
    let (cell, sha, file) = match *rest {
        [cell, sha] => (cell, sha, None),
        [cell, sha, file] => (cell, sha, Some(file)),
        _ => return Response::error(404, "no such pending route"),
    };
    let none = || Response::error(404, &format!("{cell} has no clip {sha}"));
    let Some(c) = pose::candidates(run, cell)
        .into_iter()
        .find(|c| c.sha256 == sha)
    else {
        return none();
    };
    if let Some(f) = file.and_then(|f| video(run, cell, &c.task, f)) {
        return match std::fs::read(f) {
            Ok(b) => Response::bytes("video/mp4", b),
            Err(_) => none(),
        };
    }
    let Some(t) = take(run, theme, cell, sha) else {
        return none();
    };
    let at = super::pending::address(cell, sha, q);
    let pictures: Vec<Value> = t
        .pictures
        .iter()
        .enumerate()
        .map(|(k, (_, frames))| json!({"picture": at(&format!("/{k}.png")), "frames": frames}))
        .collect();
    let videos: Vec<Value> = [
        ("the model's video", "video.mp4"),
        ("the driver", "driver.mp4"),
    ]
    .iter()
    .filter(|(_, f)| video(run, cell, &c.task, f).is_some())
    .map(|(what, f)| json!({"what": what, "src": at(&format!("/{f}"))}))
    .collect();
    let still = pose::original_path(run, cell)
        .is_file()
        .then(|| super::pending::pose_address(cell, "original.png", q));
    match file {
        None => Response::json(&json!({
            "cell": cell,
            "sha256": sha,
            "size": pose::original_size(run, cell).map(|[w, h]| [w / 4, h / 4]),
            "clear": t.clear,
            "pictures": pictures,
            "still": still,
            "recipe": recipe(&c),
            "videos": videos,
        })),
        Some(f) => match f
            .strip_suffix(".png")
            .and_then(|k| k.parse::<usize>().ok())
            .and_then(|k| t.pictures.get(k))
        {
            Some((b, _)) => Response::bytes(gp_theme::pix::media_type(b), b.clone()),
            None => none(),
        },
    }
}
