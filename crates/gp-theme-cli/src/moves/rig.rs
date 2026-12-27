//! A move's rig (`gp move rig`; docs/moves.md, "The rig"; GitHub issue
//! 379): a plain render of the move, a neutral figure doing it over
//! white, kept in the move's folder as `rig.mp4`. Found footage has a
//! busy background, a small performer and clothes, so it measures and
//! drives roughly. The render does both well, and one serves every
//! character.
//!
//! The render is one paid call to a motion-transfer service, Viggle
//! (its API as the owner's trials of 2026-12-26 used it): `POST
//! /v1/renders`, a multipart form with `image` (the figure),
//! `motion_video` (the move, cropped to its performer) and
//! `background_mode=solid`, answers `{"id", "status": "queued"}`; `GET
//! /v1/videos/ID` gives `status` (`ready`, `failed` or `cancelled` at its
//! end) and, ready, `video_url`. A credit is a second of video. The
//! service deletes a result after 24 hours, so it is fetched at once.
//! The call is made with curl, as Runway's are
//! ([`crate::theme_runway::send`]): the key goes on curl's standard
//! input, never in its arguments, and no message shows it.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::driver::{Driver, Length};
use super::{Move, RECORD, ffmpeg, folder, measure, sha_of, shown};
use crate::Outcome;
use crate::theme_generate::{Entry, Person, spend_gate};
use crate::theme_runway::{self as rw, Key};

/// The rig's file in a move's folder.
pub(crate) const FILE: &str = "rig.mp4";
/// The library's own figure, beside the moves.
pub(crate) const FIGURE: &str = "figure.png";
/// The library's ledger of rigs' calls, beside the moves.
const LEDGER: &str = "ledger.jsonl";
/// The service, and its API's address. `GP_VIGGLE_API` replaces the
/// address (the tests' local fake).
const SERVICE: &str = "viggle";
const API: &str = "https://apis.viggle.ai";
/// The keychain item `security` finds the key under.
pub(crate) const KEYCHAIN_SERVICE: &str = "game-printer-viggle";
/// The most the move's video is sent as, wide and high.
const SIZE: [u32; 2] = [720, 1280];
/// The words that made a good figure.
pub(crate) const FIGURE_WORDS: &str = "A plain matte light-grey human mannequin with no face, no hair and no clothes: a smooth egg-shaped head, simple jointed limbs, mitten hands and plain feet. Adult human proportions, standing upright facing the camera, feet slightly apart, arms hanging relaxed at its sides.";

/// A move's rig, the `[rig]` table of its record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rig {
    /// The service that rendered it.
    pub service: String,
    /// Its file in the move's folder, and its sha256.
    pub file: String,
    pub sha256: String,
    /// The figure it was rendered on, by the sha256 of its picture.
    pub figure: String,
    /// The move's video it was made from, by its sha256.
    pub source: String,
    /// The day it was made, what it cost in the service's credits, and
    /// the service's id of the render.
    pub made: String,
    pub credits: u32,
    pub render: String,
    /// The move whose rig it was cut from (`gp move trim`), which cost
    /// nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_from: Option<String>,
    /// Its length in seconds, its size and its frames a second.
    pub seconds: f64,
    pub size: [u32; 2],
    pub fps: f64,
    /// Its own measure: the figure's box, `x, y, w, h` in its pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performer: Option<[u32; 4]>,
    /// Its own measure: the spans that loop, the best first.
    #[serde(default, rename = "loop", skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<measure::Loop>,
}

/// A move's rig as it stands.
pub(crate) enum State<'a> {
    None,
    Current(&'a Rig),
    /// Not of the move's video or the library's figure as they are now,
    /// and why.
    Stale(&'a Rig, String),
}

/// The sha256 of the library's figure, when it has one.
pub(crate) fn figure_now(root: &Path) -> Option<String> {
    sha_of(&root.join(FIGURE)).ok()
}

impl Rig {
    /// Measures its file in `dir`: its length, size and rate, the
    /// figure's box and the loops of `min` seconds or more.
    pub fn measured(&mut self, dir: &Path, min: f64) -> Result<()> {
        let (m, s) = measure::measure(&dir.join(&self.file))?;
        self.loops = s.loops(&m, min);
        (self.seconds, self.size, self.fps) = (m.seconds, [m.width, m.height], m.fps);
        self.performer = m.performer;
        Ok(())
    }

    /// Why it is stale, when it is: its file is gone, the move's video
    /// (`source`, its sha256 now) is not the one it was made from, or
    /// the library's figure (`figure`) is not the one it was rendered on.
    pub fn stale(&self, dir: &Path, source: &str, figure: Option<&str>) -> Option<String> {
        if !dir.join(&self.file).is_file() {
            Some(format!("its file {} is gone", self.file))
        } else if self.source != source {
            Some("the move's video has changed since it was made".to_owned())
        } else if figure.is_some_and(|f| f != self.figure) {
            Some("the library's figure is not the one it was rendered on".to_owned())
        } else {
            None
        }
    }
}

impl Move {
    /// Its rig as it stands, in its folder `dir`, for its video as it
    /// is now (`source`, its sha256).
    pub(crate) fn rig_state(&self, dir: &Path, source: &str) -> State<'_> {
        let figure = dir.parent().and_then(figure_now);
        match &self.rig {
            None => State::None,
            Some(r) => match r.stale(dir, source, figure.as_deref()) {
                Some(why) => State::Stale(r, why),
                None => State::Current(r),
            },
        }
    }

    /// Its rig as it stands, its video read for what it is now.
    pub(crate) fn rig_now(&self, dir: &Path) -> State<'_> {
        if self.rig.is_none() {
            return State::None;
        }
        let source = sha_of(&dir.join(&self.file)).unwrap_or_default();
        self.rig_state(dir, &source)
    }

    /// Its current rig, when it has one.
    pub(crate) fn rigged(&self, dir: &Path) -> Option<&Rig> {
        match self.rig_now(dir) {
            State::Current(r) => Some(r),
            _ => None,
        }
    }
}

/// The key, from the first of: `VIGGLE_API_KEY`, the macOS keychain
/// (`security find-generic-password -s game-printer-viggle -w`),
/// `$GP_HOME/secrets/viggle`, which must be readable by its owner only,
/// and `~/.viggle`. `GP_VIGGLE_KEYCHAIN=0` skips the keychain.
fn load_key(home: &Path) -> Result<Key> {
    if let Ok(k) = std::env::var("VIGGLE_API_KEY")
        && !k.trim().is_empty()
    {
        return Key::of("Viggle", &k, "VIGGLE_API_KEY");
    }
    if cfg!(target_os = "macos") && std::env::var("GP_VIGGLE_KEYCHAIN").as_deref() != Ok("0") {
        let out = Command::new("security")
            .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-w"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        if let Ok(o) = out
            && o.status.success()
        {
            let k = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if !k.is_empty() {
                return Key::of("Viggle", &k, "the keychain");
            }
        }
    }
    let file = home.join("secrets").join(SERVICE);
    if file.is_file() {
        return rw::key_file("Viggle", &file);
    }
    let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".viggle"));
    if let Some(f) = own.filter(|f| f.is_file()) {
        let k = fs::read_to_string(&f).with_context(|| f.display().to_string())?;
        return Key::of("Viggle", &k, &f.display().to_string());
    }
    bail!(
        "no Viggle API key: set VIGGLE_API_KEY, or add it to the keychain (security add-generic-password -s {KEYCHAIN_SERVICE} -a \"$USER\" -w), or write it to {} with mode 600, or to ~/.viggle",
        file.display()
    )
}

/// What `gp move rig` was asked.
pub(super) struct Asked<'a> {
    pub name: &'a str,
    pub figure: Option<&'a Path>,
    pub render: Option<&'a str>,
    pub again: bool,
    pub dry_run: bool,
    pub yes: bool,
}

/// How to get a figure, for a library with none.
fn no_figure(root: &Path) -> String {
    format!(
        "the library has no figure ({}) and none was named: a rig is the move done by a plain figure. Make a picture of one on a flat ground, with words such as \"{FIGURE_WORDS}\", then gp move figure FILE keeps it for every rig, or --figure FILE names it for this one (docs/moves.md, \"The rig\")",
        root.join(FIGURE).display()
    )
}

/// A picture's kind by its first bytes: its file's ending and its type.
fn picture_kind(bytes: &[u8], file: &Path) -> Result<(&'static str, &'static str)> {
    Ok(match bytes {
        [0x89, b'P', b'N', b'G', ..] => ("png", "image/png"),
        [0xFF, 0xD8, ..] => ("jpg", "image/jpeg"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => ("webp", "image/webp"),
        _ => bail!("the figure {} is no PNG, JPEG or WebP", file.display()),
    })
}

/// `gp move figure`: keeps `file` as the library's figure, or with none
/// says which it has.
pub(super) fn figure(root: &Path, file: Option<&Path>) -> Result<Outcome> {
    let to = root.join(FIGURE);
    let Some(file) = file else {
        let Some(sha) = figure_now(root) else {
            bail!("{}", no_figure(root));
        };
        return Ok(Outcome::ok(
            json!({"figure": to, "sha256": sha}),
            format!("The library's figure: {}, sha256 {sha}.\n", to.display()),
        ));
    };
    let bytes = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    if picture_kind(&bytes, file)?.0 != "png" {
        bail!(
            "the figure {} is no PNG: the library keeps it as {FIGURE}",
            file.display()
        );
    }
    fs::create_dir_all(root).with_context(|| format!("making {}", root.display()))?;
    fs::write(&to, &bytes).with_context(|| format!("writing {}", to.display()))?;
    let sha = gp_theme::format::sha256_hex(&bytes);
    // The rigs rendered on another figure are stale now.
    let stale: Vec<String> = super::all(root)?
        .into_iter()
        .filter(|(m, _)| m.rig.as_ref().is_some_and(|r| r.figure != sha))
        .map(|(m, _)| m.name)
        .collect();
    let mut text = format!(
        "Kept {} as the library's figure, sha256 {sha}.\n",
        to.display()
    );
    if !stale.is_empty() {
        let _ = writeln!(
            text,
            "The rigs of {} were rendered on another figure and are stale now: gp move rig NAME --again makes one anew.",
            stale.join(", ")
        );
    }
    Ok(Outcome::ok(
        json!({"figure": to, "sha256": sha, "stale": stale}),
        text,
    ))
}

/// One line of the library's ledger.
fn ledger(root: &Path, e: &Entry) -> Result<()> {
    let line = gp_theme::record_format::json_line(gp_theme::record_format::Kind::Ledger, e)
        .map_err(|e| anyhow!(e))?;
    gp_evidence::jsonl::append_synced(&root.join(LEDGER), &line)?;
    Ok(())
}

/// The service's answer cut short, for a message.
fn short(body: &str) -> String {
    let b: String = body.chars().take(300).collect();
    if b.trim().is_empty() {
        "no answer".to_owned()
    } else {
        b
    }
}

/// A file as a field of curl's form, which reads `;`, `,` and quotes in
/// a path as its own.
fn form_file(field: &str, file: &Path, kind: &str) -> Result<String> {
    let path = file.display().to_string();
    if path.contains(['"', ';', ',', '\\', '\n']) {
        bail!("{path}: a path curl's form can't name (set TMPDIR to a plain folder)");
    }
    Ok(format!("form = \"{field}=@{path};type={kind}\"\n"))
}

/// The render: asked for, unless `render` names one already paid for,
/// waited on and fetched to `to`. Its id.
fn render(
    api: &str,
    key: &Key,
    root: &Path,
    entry: &dyn Fn(&str) -> Entry,
    form: Option<&str>,
    render: Option<&str>,
    to: &Path,
) -> Result<String> {
    let id = match (render, form) {
        (Some(id), _) => id.to_owned(),
        (None, Some(form)) => {
            ledger(root, &entry("submitting"))?;
            let r = rw::send(key, "POST", &format!("{api}/v1/renders"), form, 600)?;
            let id = r.json()["id"].as_str().map(str::to_owned);
            let Some(id) = id.filter(|_| (200..300).contains(&r.status)) else {
                let why = format!("HTTP {}: {}", r.status, short(&r.body));
                let mut x = entry("rejected");
                x.note = Some(why.clone());
                ledger(root, &x)?;
                bail!("the render was refused ({why})");
            };
            let mut x = entry("submitted");
            x.task = Some(id.clone());
            ledger(root, &x)?;
            id
        }
        (None, None) => bail!("no render to ask for and none to take up"),
    };
    let take = format!("take it up within 24 hours with --render {id}");
    let end = Instant::now() + Duration::from_secs(1200);
    let v = loop {
        let r = rw::send(key, "GET", &format!("{api}/v1/videos/{id}"), "", 120)?;
        let v = r.json();
        match v["status"].as_str() {
            Some("ready" | "failed" | "cancelled") => break v,
            _ if !r.retryable() && !(200..300).contains(&r.status) => {
                bail!(
                    "the render {id} can't be read (HTTP {}: {}): {take}",
                    r.status,
                    short(&r.body)
                )
            }
            _ if Instant::now() > end => {
                bail!("the render {id} had not ended after 20 minutes: {take}")
            }
            _ => std::thread::sleep(Duration::from_secs(3)),
        }
    };
    let status = v["status"].as_str().unwrap_or_default().to_owned();
    if form.is_some() {
        let mut x = entry("ended");
        x.task = Some(id.clone());
        x.status = Some(status.clone());
        x.credits = Some(if status == "ready" { x.credits_est } else { 0 });
        ledger(root, &x)?;
    }
    if status != "ready" {
        bail!(
            "the render {id} {status}: {}",
            v["error"]
                .as_str()
                .or(v["message"].as_str())
                .unwrap_or("no reason given")
        );
    }
    let url = v["video_url"]
        .as_str()
        .ok_or_else(|| anyhow!("the render {id} is ready with no video_url: {take}"))?;
    rw::download(url, to).with_context(|| take.clone())?;
    let mut x = entry("downloaded");
    x.task = Some(id.clone());
    x.result = Some(to.display().to_string());
    ledger(root, &x)?;
    Ok(id)
}

/// `gp move rig`: renders the move on the figure, one paid call, and
/// keeps the render in the move's folder with its record.
pub(super) fn rig(root: &Path, paths: &Paths, a: &Asked) -> Result<Outcome> {
    let dir = folder(root, a.name)?;
    let mut m = Move::read(&dir)?;
    let from = Driver::of(m.clone(), &dir, true)?;
    if a.render.is_none()
        && !a.again
        && let State::Current(r) = m.rig_state(&dir, &from.sha256)
    {
        bail!(
            "the move {} has a rig of this video and figure already (made {}): --again makes it anew, one more paid call",
            m.name,
            r.made
        );
    }
    let own = root.join(FIGURE);
    let (file, whose) = match a.figure {
        Some(f) => (f.to_owned(), "--figure"),
        None if own.is_file() => (own.clone(), "the library's"),
        None => bail!("{}", no_figure(root)),
    };
    let picture = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
    let (ext, kind) = picture_kind(&picture, &file)?;
    let figure = gp_theme::format::sha256_hex(&picture);
    // The move as a clip's driver is made ready: cropped to its
    // performer, small, with no sound.
    let crop = from.performer_for(SIZE);
    let tmp = tempfile::tempdir()?;
    let motion = from.ready(
        crop,
        SIZE,
        Length::Whole,
        false,
        &tmp.path().join("motion.mp4"),
    )?;
    let credits = ((motion.seconds - 0.05).ceil() as u32).max(1);
    let to = dir.join(FILE);
    let mut text = format!(
        "{}: a rig, the move rendered on a plain figure over white, one paid call to Viggle\n  move: {}, sha256 {}, {} by {}, {} s\n  crop: {}\n  sent: the move's video is SENT to Viggle ({API}), {:.2} s, {} by {}, {:.1} MB, no sound, with the figure\n  figure: {}, sha256 {} ({whose})\n  kept: {} and [rig] in {RECORD}\n  cost: {credits} Viggle credits: 1 a second of the video, rounded up\n  rights: the move's rights are {}{}\n",
        m.name,
        m.name,
        gp_mcp::pose::sha12(&from.sha256),
        from.size[0],
        from.size[1],
        from.seconds,
        match crop {
            Some([x, y, w, h]) => format!("the move's performer box {x},{y},{w},{h}"),
            None => "none, the whole frame: the move has no performer box".to_owned(),
        },
        motion.seconds,
        motion.size[0],
        motion.size[1],
        motion.bytes as f64 / 1e6,
        file.display(),
        gp_mcp::pose::sha12(&figure),
        to.display(),
        from.rights(),
        if from.released() {
            ""
        } else {
            ": its video goes to an outside service, and a rig of it is for trials"
        },
    );
    if a.figure.is_some() && figure_now(root).is_some_and(|f| f != figure) {
        text.push_str("  note: this figure is not the library's, so the rig reads as stale: gp move figure FILE keeps one for every rig\n");
    }
    if let Some(id) = a.render {
        let _ = writeln!(
            text,
            "  render: {id}, paid for already, taken up with no new call"
        );
    }
    let mut out = json!({
        "name": m.name, "credits": if a.render.is_some() { 0 } else { credits },
        "seconds": motion.seconds, "size": motion.size, "bytes": motion.bytes, "crop": crop,
        "figure": file, "figure_sha256": figure, "service": SERVICE, "rig": to,
        "rights": from.rights(), "dry_run": a.dry_run,
    });
    if a.dry_run {
        text.push_str("dry run: no call was made and nothing was written\n");
        return Ok(Outcome::ok(out, text));
    }
    if a.render.is_none() {
        spend_gate(a.yes, Person::here())?.confirm(
            &text,
            &format!("Send the move's video to Viggle and spend {credits} Viggle credits?"),
        )?;
    }
    let key = load_key(&paths.home)?;
    let api = std::env::var("GP_VIGGLE_API").unwrap_or_else(|_| API.to_owned());
    let api = api.trim_end_matches('/');
    let sent = tmp.path().join(format!("figure.{ext}"));
    fs::write(&sent, &picture)?;
    let form = format!(
        "{}{}form = \"background_mode=solid\"\n",
        form_file("image", &sent, kind)?,
        form_file("motion_video", &motion.file, "video/mp4")?
    );
    let call = format!("rig:{}", m.name);
    let entry = |event: &str| Entry {
        event: event.to_owned(),
        call: call.clone(),
        key: format!("{call}@{}", &from.sha256[..16.min(from.sha256.len())]),
        model: SERVICE.to_owned(),
        credits_est: credits,
        provider: SERVICE.to_owned(),
        unit: "credits".to_owned(),
        ..Entry::default()
    };
    // The render lands beside the rig, then takes its name: a rig is
    // whole or not there.
    let part = dir.join(format!(".{FILE}.part"));
    let asked = a.render.is_none().then_some(form.as_str());
    let id = render(api, &key, root, &entry, asked, a.render, &part)
        .map_err(|e| anyhow!("{}", key.redact(&format!("{e:#}"))))?;
    fs::rename(&part, &to).with_context(|| format!("naming {}", to.display()))?;
    let mut r = Rig {
        service: SERVICE.to_owned(),
        file: FILE.to_owned(),
        sha256: sha_of(&to)?,
        figure,
        source: from.sha256.clone(),
        made: gp_cli_kit::dates::today(),
        credits,
        render: id.clone(),
        ..Rig::default()
    };
    r.measured(&dir, measure::LOOP_MIN)?;
    m.rig = Some(r);
    m.write(&dir)?;
    out["render"] = json!(id);
    let o = shown(
        &m,
        &dir,
        &format!(
            "Made the rig of {}: render {id}, {credits} Viggle credits, kept as {}.\n",
            m.name,
            to.display()
        ),
    );
    out["move"] = o.json;
    Ok(Outcome::ok(out, o.text))
}

/// A rigged move's rig cut as its source was, from `start` for `length`
/// seconds, into the new move's folder `into`: the new move's rig, for
/// no new call. The new move's own video is not yet known, so its
/// sha256 is set when the move lands.
pub(super) fn cut(
    parent: &Move,
    rig: &Rig,
    dir: &Path,
    into: &Path,
    start: f64,
    length: f64,
) -> Result<Rig> {
    let to = into.join(FILE);
    let (ss, t) = (start.to_string(), length.to_string());
    let from = dir.join(&rig.file);
    let all: Vec<&std::ffi::OsStr> = ["-ss".as_ref(), ss.as_ref(), "-i".as_ref()]
        .into_iter()
        .chain([from.as_os_str(), "-t".as_ref(), t.as_ref()])
        .chain(
            ["-map", "0:v:0", "-an", "-c:v", "libx264", "-preset", "fast"]
                .into_iter()
                .chain(["-crf", "18", "-pix_fmt", "yuv420p", "-movflags"])
                .chain(["+faststart"])
                .map(std::ffi::OsStr::new),
        )
        .chain([to.as_os_str()])
        .collect();
    ffmpeg(&all, "cut the rig")?;
    Ok(Rig {
        sha256: sha_of(&to)?,
        credits: 0,
        cut_from: Some(parent.name.clone()),
        loops: Vec::new(),
        ..rig.clone()
    })
}
