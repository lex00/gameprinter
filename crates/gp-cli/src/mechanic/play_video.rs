//! The screen page's RECORD VIDEO (GitHub issue 257; docs/mechanic-page.md,
//! "A video of your play"): the person plays and gets a video file of what
//! they saw and heard, kept under the home with the presses beside it.
//!
//! | Route | What |
//! |---|---|
//! | `POST api/video/piece?name=NAME&at=BYTES` | One piece of the recording, the body as the browser's recorder gave it, written at `at`: the file's length so far, so a piece sent twice or out of order is refused (409) and nothing is written twice |
//! | `POST api/video/done` | `{"name", "type", "frames", "about"}`: the recording ended. The file is written again with its length (`ffmpeg -c copy`, nothing encoded again; left as it is with no ffmpeg), the model's frames (`frames`, a frames file the model's page plays with `run=`) go beside it as `NAME.frames`, and what it was (`about`: the view, the pictures, a clip's number) as `NAME.json`. Answers `{path, bytes, seconds}` |
//!
//! The files are `$GP_HOME/videos/GAME/NAME.webm` (or `.mp4`, as `type`
//! says): the person's ROM's pictures and sound, on their own machine,
//! never in a repo.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use super::http::{Request, Response};
use super::session::name_ok;

/// The folder a game's videos go to.
pub(crate) fn dir(home: &Path, game: &str) -> PathBuf {
    home.join("videos").join(game)
}

/// The file's ending for the recorder's type: mp4 when it says so (Safari's
/// recorder), webm otherwise.
fn ending(kind: &str) -> &'static str {
    if kind.starts_with("video/mp4") {
        "mp4"
    } else {
        "webm"
    }
}

/// The recording's file: `None` for a name that isn't a plain one.
fn file(home: &Path, game: &str, name: &str, kind: &str) -> Option<PathBuf> {
    (name_ok(name) && name_ok(game))
        .then(|| dir(home, game).join(format!("{name}.{}", ending(kind))))
}

/// The routes under `api/video/`; None for any other path.
pub(crate) fn route(home: &Path, game: &str, req: &Request) -> Option<Response> {
    if req.method != "POST" {
        return None;
    }
    match req.path.as_str() {
        "/api/video/piece" => Some(piece(home, game, req)),
        "/api/video/done" => Some(done(home, game, req)),
        _ => None,
    }
}

fn piece(home: &Path, game: &str, req: &Request) -> Response {
    let kind = req.param("type").unwrap_or("video/webm");
    let Some(path) = file(home, game, req.param("name").unwrap_or(""), kind) else {
        return Response::error(
            400,
            "a video's name is small letters, digits, - and _ (?name=NAME)",
        );
    };
    let Some(at) = req.param("at").and_then(|a| a.parse::<u64>().ok()) else {
        return Response::error(400, "say where the piece goes: the bytes before it (?at=N)");
    };
    if let Err(e) = fs::create_dir_all(path.parent().unwrap_or(home)) {
        return Response::error(
            500,
            &format!("can't make {}: {e}", dir(home, game).display()),
        );
    }
    let have = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if at == 0 && have > 0 {
        return Response::error(
            409,
            &format!(
                "{} is there already: a new recording takes a new name",
                path.display()
            ),
        );
    }
    if at != have {
        return Response::error(
            409,
            &format!("the piece goes at {at}, but the file has {have} bytes"),
        );
    }
    let wrote = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(&req.body));
    match wrote {
        Ok(()) => Response::json(&json!({"bytes": have + req.body.len() as u64})),
        Err(e) => Response::error(500, &format!("can't write {}: {e}", path.display())),
    }
}

fn done(home: &Path, game: &str, req: &Request) -> Response {
    let v: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let name = v["name"].as_str().unwrap_or("");
    let kind = v["type"].as_str().unwrap_or("video/webm");
    let Some(path) = file(home, game, name, kind) else {
        return Response::error(400, "a video's name is small letters, digits, - and _");
    };
    if !path.is_file() {
        return Response::error(404, &format!("no recording {}", path.display()));
    }
    let seconds = with_length(&path);
    let base = path.with_extension("");
    // The side file names a frames file only when one was written: words
    // that are no frames file are not kept (GitHub issue 284).
    let frames = v["frames"]
        .as_str()
        .filter(|f| gp_runtime::frames::is_frames(f));
    if let Some(frames) = frames
        && let Err(e) = fs::write(base.with_extension("frames"), frames)
    {
        return Response::error(
            500,
            &format!("can't write the presses beside {}: {e}", path.display()),
        );
    }
    let about = json!({
        "game": game,
        "video": path.file_name().map(|n| n.to_string_lossy().into_owned()),
        "frames": frames.is_some().then(|| format!("{name}.frames")),
        "seconds": seconds,
        "about": v["about"],
    });
    if let Err(e) = fs::write(
        base.with_extension("json"),
        serde_json::to_string_pretty(&about).unwrap_or_default() + "\n",
    ) {
        return Response::error(500, &format!("can't write {}.json: {e}", base.display()));
    }
    Response::json(&json!({
        "path": path.display().to_string(),
        "bytes": fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        "seconds": seconds,
    }))
}

/// The recording written again with its length (a browser's recorder
/// writes its pieces as they come, so the file has none: players can't
/// seek in it and ffprobe says N/A), a copy of its streams. Its length in
/// seconds; None with no ffmpeg or ffprobe, the file then left as it was.
fn with_length(path: &Path) -> Option<f64> {
    let tmp = path.with_extension(format!("whole.{}", path.extension()?.to_string_lossy()));
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(path)
        .args(["-c", "copy"])
        .arg(&tmp)
        .output()
        .is_ok_and(|o| o.status.success());
    if ok {
        fs::rename(&tmp, path).ok()?;
    } else {
        let _ = fs::remove_file(&tmp);
    }
    let o = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .ok()?;
    String::from_utf8_lossy(&o.stdout).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(path: &str, query: &str, body: &[u8]) -> Request {
        Request {
            method: "POST".into(),
            path: path.into(),
            query: query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            headers: Default::default(),
            body: body.to_vec(),
        }
    }

    /// The pieces go in order into one file under the home's videos, a
    /// piece sent again or out of order is refused and changes nothing,
    /// and a name with a path in it is no name.
    #[test]
    fn a_videos_pieces_go_in_order_into_one_file_under_the_home() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let send = |at: &str, body: &[u8]| {
            route(
                home,
                "agame",
                &req("/api/video/piece", &format!("name=play-1&at={at}"), body),
            )
            .unwrap()
        };
        assert_eq!(send("0", b"abc").status, 200);
        assert_eq!(send("3", b"de").status, 200);
        let again = send("3", b"de");
        assert_eq!(
            again.status,
            409,
            "{}",
            String::from_utf8_lossy(&again.body)
        );
        assert_eq!(send("9", b"zz").status, 409);
        assert_eq!(
            send("0", b"new").status,
            409,
            "a name already used is refused"
        );
        assert_eq!(
            fs::read(home.join("videos/agame/play-1.webm")).unwrap(),
            b"abcde"
        );
        for bad in [
            "name=..%2Fx&at=0",
            "name=../x&at=0",
            "name=A&at=0",
            "name=play-2",
        ] {
            let r = route(home, "agame", &req("/api/video/piece", bad, b"x")).unwrap();
            assert_eq!(r.status, 400, "{bad}");
        }
        assert!(!home.join("videos/x.webm").exists());
        let mp4 = route(
            home,
            "agame",
            &req("/api/video/piece", "name=play-3&at=0&type=video/mp4", b"m"),
        )
        .unwrap();
        assert_eq!(mp4.status, 200);
        assert!(home.join("videos/agame/play-3.mp4").is_file());
        assert!(route(home, "agame", &req("/api/video/other", "", b"")).is_none());
    }

    /// The end of a recording keeps the model's frames beside it as a
    /// frames file and what it was as NAME.json; an unknown recording is a
    /// 404. The file itself isn't a video here, so ffmpeg (where there is
    /// one) leaves it as it was.
    #[test]
    fn a_videos_end_keeps_the_presses_and_what_it_was_beside_it() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        assert_eq!(
            route(
                home,
                "agame",
                &req("/api/video/piece", "name=play-1&at=0", b"not a video")
            )
            .unwrap()
            .status,
            200
        );
        let body = json!({"name": "play-1", "type": "video/webm;codecs=vp9,opus", "frames": "gp-frames 1\n00\n01\n", "about": {"view": "solo", "pictures": "a-theme"}});
        let r = route(
            home,
            "agame",
            &req("/api/video/done", "", body.to_string().as_bytes()),
        )
        .unwrap();
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        let said: Value = serde_json::from_slice(&r.body).unwrap();
        assert!(
            said["path"]
                .as_str()
                .unwrap()
                .ends_with("videos/agame/play-1.webm")
        );
        assert_eq!(
            fs::read(home.join("videos/agame/play-1.webm")).unwrap(),
            b"not a video"
        );
        assert_eq!(
            fs::read_to_string(home.join("videos/agame/play-1.frames")).unwrap(),
            "gp-frames 1\n00\n01\n"
        );
        let about: Value = serde_json::from_str(
            &fs::read_to_string(home.join("videos/agame/play-1.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            (about["frames"].as_str(), about["about"]["view"].as_str()),
            (Some("play-1.frames"), Some("solo"))
        );
        let none = route(
            home,
            "agame",
            &req("/api/video/done", "", br#"{"name":"play-9"}"#),
        )
        .unwrap();
        assert_eq!(none.status, 404);
    }

    /// GitHub issue 284: frames that are no frames file are not written,
    /// and the side file then names none.
    #[test]
    fn the_side_file_names_a_frames_file_only_when_one_was_written() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let piece = req("/api/video/piece", "name=play-2&at=0", b"not a video");
        assert_eq!(route(home, "agame", &piece).unwrap().status, 200);
        let body = json!({"name": "play-2", "frames": "not frames"});
        let r = route(
            home,
            "agame",
            &req("/api/video/done", "", body.to_string().as_bytes()),
        )
        .unwrap();
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        assert!(!home.join("videos/agame/play-2.frames").exists());
        let about: Value = serde_json::from_str(
            &fs::read_to_string(home.join("videos/agame/play-2.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(about["frames"], Value::Null, "{about}");
    }
}
