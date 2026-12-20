//! `GET /api/screen/sprite-runs?id=CLIP`: a corpus clip's sprite runs for
//! the screen page, from the scan `gp picture --sprites` makes
//! ([`crate::picture::run`]): the runs of frames where the original shows a
//! sprite the model doesn't (missing) or the model draws one the original
//! doesn't (extra), each with its frames, the first frame's sprites and the
//! missing sprites' boxes on every frame of it, for the page to box them on
//! the original's side.
//!
//! The scan plays the clip on both games, which takes seconds to minutes,
//! so it runs off the page's thread: the first ask starts it and answers
//! `scanning`, and the page asks again until it answers `done` (or
//! `failed`, with why). Its lines are kept in
//! `$GP_HOME/work/screen-sprites/GAME/MODEL/CLIP.INPUT.jsonl`, by the clip,
//! its input and the model's version, so opening the list twice scans
//! once, a new server finds them, and a changed model or a clip made again
//! under the same ID scans again.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::http::Response;
use super::review::Rebuild;

/// What a scan is asked: the game's package folder, its module, the clip,
/// and the file its lines go to.
pub(crate) struct Asked {
    pub game: PathBuf,
    pub module: Option<PathBuf>,
    pub id: String,
    pub out: PathBuf,
}

/// The scan: `gp picture --sprites` on one clip, writing its lines to
/// `out`. A test gives its own.
pub(crate) type Scan = Arc<dyn Fn(&Paths, &Asked) -> Result<()> + Send + Sync>;

/// The scans running and the ones that failed, by the file they make.
pub(crate) struct SpriteRuns {
    scan: Scan,
    running: Mutex<HashSet<PathBuf>>,
    failed: Mutex<HashMap<PathBuf, String>>,
    /// One scan at a time: they share a run folder and the machine.
    one: Arc<Mutex<()>>,
}

impl Default for SpriteRuns {
    fn default() -> Self {
        Self::with(Arc::new(picture_scan))
    }
}

impl SpriteRuns {
    pub(crate) fn with(scan: Scan) -> Self {
        Self {
            scan,
            running: Mutex::default(),
            failed: Mutex::default(),
            one: Arc::default(),
        }
    }
}

/// The real scan: the clip played through `gp picture --sprites`, the
/// package's scored set, in a run of the server's own.
fn picture_scan(paths: &Paths, a: &Asked) -> Result<()> {
    let name = a
        .game
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("game");
    let args = crate::picture::PictureArgs {
        game: a.game.clone(),
        run: format!("screen-sprites-{name}"),
        module: a.module.clone(),
        model: None,
        assets: None,
        rom: None,
        clip: Some(a.id.clone()),
        top: 0,
        shots: None,
        shots_dir: None,
        sprites: Some(a.out.clone()),
        propose: false,
        line: None,
        apart: false,
    };
    let o = crate::picture::run(&args, paths)?;
    if let Some(e) = o.json["clips"][&a.id]["error"].as_str() {
        bail!("{} can't be played: {e}", a.id);
    }
    Ok(())
}

/// The file a clip's scan on a model version is kept in, named by the
/// clip's ID and what it plays now (`input`,
/// [`crate::clip_score::CorpusClip::input_key`]): a clip made again under
/// the same ID scans again. Until GitHub issue 260 it was the ID alone, and
/// the page got the runs of the clip's old input.
fn kept(paths: &Paths, game: &str, model: &str, id: &str, input: &str) -> PathBuf {
    let model = if model.is_empty() { "none" } else { model };
    paths
        .home
        .join("work/screen-sprites")
        .join(game)
        .join(model)
        .join(format!("{id}.{input}.jsonl"))
}

/// The route. `game` is the server's game, `rb` what it knows of the
/// games checkout.
pub(crate) fn route(
    runs: &Arc<SpriteRuns>,
    paths: &Paths,
    game: &str,
    rb: Option<&Rebuild>,
    id: Option<&str>,
) -> Result<Response> {
    let Some(id) = id.filter(|i| !i.is_empty() && !i.contains(['/', '\\'])) else {
        return Ok(Response::error(400, "id is the corpus clip's"));
    };
    let Some(rb) = rb else {
        return Ok(Response::error(404, "no games checkout: no corpus"));
    };
    let Ok(clip) = crate::clip_score::corpus_clip(&rb.game, id) else {
        return Ok(Response::error(404, "no such corpus clip"));
    };
    let input = match clip.input_key() {
        Ok(k) => k,
        Err(e) => return Ok(Response::error(404, &format!("{e:#}"))),
    };
    let model = crate::progress_measure::model_key(&rb.game);
    let file = kept(paths, game, &model, id, &input);
    let short = &model[..model.len().min(8)];
    let kept_runs = || -> Result<Option<Response>> {
        let Ok(text) = fs::read_to_string(&file) else {
            return Ok(None);
        };
        let (frames, list) = runs_of(&text)?;
        Ok(Some(Response::json(&json!({
            "id": id, "model": short, "state": "done", "frames": frames, "runs": list,
        }))))
    };
    if let Some(r) = kept_runs()? {
        return Ok(r);
    }
    // A failure is told once; the next ask scans again.
    if let Some(e) = runs.failed.lock().expect("failed lock").remove(&file) {
        return Ok(Response::json(
            &json!({"id": id, "model": short, "state": "failed", "error": e}),
        ));
    }
    let scanning = json!({"id": id, "model": short, "state": "scanning"});
    if !runs
        .running
        .lock()
        .expect("running lock")
        .insert(file.clone())
    {
        return Ok(Response::json(&scanning));
    }
    // A scan that ended between the read above and this turn left its
    // file: answer from it, with no second scan.
    match kept_runs() {
        Ok(None) => {}
        kept => {
            runs.running.lock().expect("running lock").remove(&file);
            return kept.map(|r| r.expect("a file's runs"));
        }
    }
    let asked = Asked {
        game: rb.game.clone(),
        module: rb.module_now(),
        id: id.to_owned(),
        out: file.with_extension("jsonl.part"),
    };
    let (runs, paths) = (runs.clone(), paths.clone());
    crate::deep_thread::spawn(move || {
        let done = {
            let _one = runs.one.lock().unwrap_or_else(|e| e.into_inner());
            fs::create_dir_all(file.parent().expect("a folder"))
                .map_err(anyhow::Error::from)
                .and_then(|()| (runs.scan)(&paths, &asked))
                .and_then(|()| Ok(fs::rename(&asked.out, &file)?))
        };
        if let Err(e) = done {
            runs.failed
                .lock()
                .expect("failed lock")
                .insert(file.clone(), format!("{e:#}"));
        }
        runs.running.lock().expect("running lock").remove(&file);
    });
    Ok(Response::json(&scanning))
}

/// The codes of a line's missing sprites and the kinds of its extra ones,
/// each sorted once: what makes a run.
fn key_of(l: &Value) -> (Vec<String>, Vec<String>) {
    let mut m: Vec<String> = list(&l["missing"]).iter().map(|x| code(&x[0])).collect();
    m.sort();
    m.dedup();
    let mut e: Vec<String> = list(&l["extra"])
        .iter()
        .map(|x| x[0].as_str().unwrap_or("").to_owned())
        .collect();
    e.sort();
    e.dedup();
    (m, e)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn code(v: &Value) -> String {
    v.as_u64()
        .map_or_else(|| v.to_string(), |c| format!("{c:03x}"))
}

/// A scan's lines (one a compared frame) as its frame count and runs: the
/// frames next to each other with the same missing codes and extra kinds,
/// as `gp picture --sprites` reports them. Each run gives its first and
/// last frame, how many sprites each side shows on its first frame, that
/// frame's missing sprites (code and box) and extra bodies (kind and box),
/// and the missing sprites' boxes on each of its frames.
pub(crate) fn runs_of(text: &str) -> Result<(usize, Vec<Value>)> {
    let lines: Vec<Value> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let frame = |l: &Value| l["frame"].as_u64().unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        let k = key_of(l);
        if k.0.is_empty() && k.1.is_empty() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < lines.len()
            && frame(&lines[j + 1]) == frame(&lines[j]) + 1
            && key_of(&lines[j + 1]) == k
        {
            j += 1;
        }
        let boxes: Vec<Vec<Value>> = lines[i..=j]
            .iter()
            .map(|x| list(&x["missing"]).iter().map(|m| m[1].clone()).collect())
            .collect();
        out.push(json!({
            "from": frame(l),
            "to": frame(&lines[j]),
            "original": list(&l["original"]).len(),
            "model": list(&l["model"]).len(),
            "missing": list(&l["missing"]).iter().map(|m| json!({"code": code(&m[0]), "box": m[1]})).collect::<Vec<_>>(),
            "extra": list(&l["extra"]).iter().map(|x| json!({"kind": x[0], "box": x[1]})).collect::<Vec<_>>(),
            "boxes": boxes,
        }));
        i = j + 1;
    }
    Ok((lines.len(), out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A made-up game's corpus with one clip, `rooftop.run.001`, whose own
    /// presses are `own`.
    fn corpus(game: &std::path::Path, own: &str) {
        fs::create_dir_all(game.join("inputs")).unwrap();
        fs::write(
            game.join("corpus.toml"),
            "[corpus]\nformat = \"1.0.0\"\nname = \"rooftop\"\nversion = \"0.1.0\"\nrecipes = \"b3:0\"\n\n\
             [target]\ngame = \"rooftop\"\nrom = \"00\"\n\n\
             [[clip]]\nid = \"rooftop.run.001\"\nname = \"a run\"\nsource = \"played\"\n\
             start = \"inputs/a.start.presses\"\npresses = \"inputs/a.presses\"\nframes = 10\n",
        )
        .unwrap();
        fs::write(
            game.join("inputs/a.start.presses"),
            "gp-presses 0\nframes 20\n",
        )
        .unwrap();
        fs::write(game.join("inputs/a.presses"), own).unwrap();
    }

    /// GitHub issue 260: a clip made again under the same ID, with other
    /// input, is scanned again; the runs of its old input are not served.
    /// The scan here writes a run of the frame the clip's own presses
    /// first press on, so the two inputs give two answers.
    #[test]
    fn a_clip_made_again_under_its_id_is_scanned_again() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths {
            store: d.path().join("home/store"),
            roms: d.path().join("home/roms"),
            home: d.path().join("home"),
        };
        let game = d.path().join("rooftop");
        corpus(&game, "gp-presses 0\nframes 10\nleft@2-4\n");
        fs::write(game.join(gp_model::MODEL_FILE), "a model").unwrap();
        let rb = Rebuild {
            game: game.clone(),
            module: None,
            follows: false,
            rom: None,
            assets: None,
        };
        let scans = Arc::new(AtomicUsize::new(0));
        let n = scans.clone();
        let runs = Arc::new(SpriteRuns::with(Arc::new(
            move |_: &Paths, a: &Asked| -> Result<()> {
                n.fetch_add(1, Ordering::SeqCst);
                let own = fs::read_to_string(a.game.join("inputs/a.presses"))?;
                let f: u64 = own
                    .split('@')
                    .nth(1)
                    .and_then(|s| s.split('-').next())
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let line = json!({"frame": f, "original": [], "model": [],
                    "missing": [[0x2a, [8, 16, 16, 16]]], "extra": []});
                fs::write(&a.out, format!("{line}\n"))?;
                Ok(())
            },
        )));
        let done = || -> Value {
            for _ in 0..500 {
                let r =
                    route(&runs, &paths, "rooftop", Some(&rb), Some("rooftop.run.001")).unwrap();
                assert_eq!(r.status, 200);
                let v: Value = serde_json::from_slice(&r.body).unwrap();
                if v["state"] != "scanning" {
                    return v;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("the scan never ended");
        };
        let first = done();
        assert_eq!(first["runs"][0]["from"], 2, "{first}");
        assert_eq!(done()["runs"], first["runs"]);
        assert_eq!(scans.load(Ordering::SeqCst), 1, "asked again: no scan");
        // Made again under the same ID: other presses, same model.
        fs::write(
            game.join("inputs/a.presses"),
            "gp-presses 0\nframes 10\nleft@6-8\n",
        )
        .unwrap();
        let again = done();
        assert_eq!(scans.load(Ordering::SeqCst), 2, "the new input is scanned");
        assert_eq!(again["runs"][0]["from"], 6, "{again}");
    }
}
