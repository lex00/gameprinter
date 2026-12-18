//! What the game's screen page shows (mechanic/screen.html, docs/mcp.md,
//! "The screen"): the original and the model side by side, one over the
//! other, or their difference, live or at a frame of a clip, in the game's
//! own pictures or in one of the person's themes. The agent asks for a view
//! with `screen_show` (or `gp mechanic screen`) so the person sees what it
//! talks about; the page applies each ask while it is open and reports what
//! it shows, which is the person's choice once they pick something
//! themselves.
//!
//! Two files under `$GP_HOME/work/serve/GAME/`, each written whole:
//! `screen-ask.json`, the agent's last ask (only the parts it set, and a
//! number that goes up with each ask), and `screen-shown.json`, what the
//! page reported last, with the ask it had applied and when. The page polls
//! the server for both, so no server needs to run for the agent to ask.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Config, Reply};

/// The views the page has.
pub const VIEWS: &[&str] = &["side", "top", "diff", "solo"];

/// The pictures word for the game's own pictures (no theme).
pub const OWN_PICTURES: &str = "game";

/// A page that reported within this long is open.
const OPEN_WITHIN_MS: u64 = 12_000;

/// How long an ask waits for an open page to show it.
const APPLY_WAIT: Duration = Duration::from_secs(4);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A game's, a mechanic's or a theme's name: letters, digits, - and _.
fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 80
        && !n.starts_with('-')
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn dir(home: &Path, game: &str) -> Result<PathBuf, String> {
    if !name_ok(game) {
        return Err(format!(
            "a game's name is letters, digits, - and _ (got {game:?})"
        ));
    }
    Ok(home.join("work").join("serve").join(game))
}

fn read(f: &Path) -> Value {
    std::fs::read(f)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// Writes `v` to `f` whole: to a file beside it, then moved over it, so a
/// reader never sees half of it.
fn write(f: &Path, v: &Value) -> Result<(), String> {
    let parent = f.parent().ok_or("no folder")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    // Its own name for each write: two of the page's reports at once
    // shared one name by the process alone, and the second's move found
    // the file already moved (the page got a 400).
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = f.with_extension(format!("json.{}.{n}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default())
        .and_then(|()| std::fs::rename(&tmp, f))
        .map_err(|e| format!("{}: {e}", f.display()))
}

/// The agent's last ask, or null.
pub fn ask_of(home: &Path, game: &str) -> Result<Value, String> {
    Ok(read(&dir(home, game)?.join("screen-ask.json")))
}

/// What the page reported last, or null.
pub fn shown_of(home: &Path, game: &str) -> Result<Value, String> {
    Ok(read(&dir(home, game)?.join("screen-shown.json")))
}

/// How long the work file counts as the agent working after its last
/// write: a refine writes on every window and trial, far more often.
pub const WORK_FRESH_MS: u64 = 120_000;

/// What the agent's work is on now (`screen-work.json`): the corpus clip
/// a refine works on, its start on the play from power-on, its length,
/// the original's frames of the window it is fitting and its last line in
/// words. The page follows it while the person isn't playing. Each write
/// keeps the clip's last window when the new event has none.
pub fn work(home: &Path, game: &str, on: &Value) -> Result<(), String> {
    let f = dir(home, game)?.join("screen-work.json");
    let old = read(&f);
    let mut v = match on {
        Value::Object(m) => Value::Object(m.clone()),
        _ => return Err("the work is an object".into()),
    };
    if old["clip"] == v["clip"] {
        for k in ["from", "to"] {
            if v.get(k).is_none() && !old[k].is_null() {
                v[k] = old[k].clone();
            }
        }
    }
    v["at_ms"] = json!(now_ms());
    write(&f, &v)
}

/// The work as last written, with `live` true while it is fresh and not
/// ended; null when nothing was written.
pub fn work_of(home: &Path, game: &str) -> Result<Value, String> {
    let mut v = read(&dir(home, game)?.join("screen-work.json"));
    if v.is_object() {
        let fresh = v["at_ms"]
            .as_u64()
            .is_some_and(|t| now_ms().saturating_sub(t) < WORK_FRESH_MS);
        v["live"] = json!(fresh && v["ended"] != json!(true));
    }
    Ok(v)
}

/// What the page shows now, as the page reports it (the server's route
/// for it): kept with the time it came.
pub fn report(home: &Path, game: &str, shown: &Value) -> Result<Value, String> {
    let mut v = match shown {
        Value::Object(m) => Value::Object(m.clone()),
        _ => return Err("the page reports an object".into()),
    };
    v["at_ms"] = json!(now_ms());
    // A picture of the screen the page sent for an ask (`snapshot`), as a
    // PNG data address: kept as its own file, with the ask it was for.
    if let Some(png) = v
        .as_object_mut()
        .and_then(|m| m.remove("frame_png"))
        .and_then(|p| p.as_str().map(str::to_owned))
    {
        let bytes = png_of_data(&png)?;
        std::fs::write(frame_file(home, game)?, bytes).map_err(|e| e.to_string())?;
        v["frame_seq"] = v["applied"].clone();
    } else {
        // The picture an earlier report kept stays named.
        let was = read(&dir(home, game)?.join("screen-shown.json"));
        if !was["frame_seq"].is_null() {
            v["frame_seq"] = was["frame_seq"].clone();
        }
    }
    write(&dir(home, game)?.join("screen-shown.json"), &v)?;
    Ok(v)
}

/// The picture of the screen the page sent last (`screen-frame.png`).
pub fn frame_file(home: &Path, game: &str) -> Result<PathBuf, String> {
    Ok(dir(home, game)?.join("screen-frame.png"))
}

/// The bytes of a `data:image/png;base64,` address; refused for anything
/// but a PNG.
fn png_of_data(uri: &str) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    let b64 = uri
        .strip_prefix("data:image/png;base64,")
        .ok_or("the page's picture is no PNG data address")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("the page's picture: {e}"))?;
    if bytes.get(..4) != Some(&[0x89, b'P', b'N', b'G']) {
        return Err("the page's picture is no PNG".into());
    }
    Ok(bytes)
}

/// The mechanic open on the game's page (`$GP_HOME/mechanics/GAME/current`).
fn open_mechanic(home: &Path, game: &str) -> Option<String> {
    let t = std::fs::read_to_string(home.join("mechanics").join(game).join("current")).ok()?;
    let t = t.trim();
    name_ok(t).then(|| t.to_owned())
}

/// What a call asks the screen to show. Every part is optional; the parts
/// left out stay as the page has them.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowArgs {
    /// The game: its folder's name in the games checkout (rooftop).
    pub game: String,
    /// A clip of the mechanic's session to show (its number), stood still
    /// at `frame`. Leave it out to keep what is shown.
    #[serde(default)]
    pub clip: Option<u64>,
    /// The mechanic whose session the clip is in; the one open on the
    /// game's page when left out.
    #[serde(default)]
    pub mechanic: Option<String>,
    /// The frame of the clip, from 0 at its start.
    #[serde(default)]
    pub frame: Option<u64>,
    /// True goes back to live play, which the person plays (no clip).
    #[serde(default)]
    pub live: bool,
    /// `game` for the game's own pictures, or the id of one of the
    /// person's themes for this game (the page lists them).
    #[serde(default)]
    pub pictures: Option<String>,
    /// side (the two side by side), top (the model over the original at
    /// `opacity`), diff (their difference, black where they match) or solo
    /// (the model alone at its own size, played live from its own start).
    #[serde(default)]
    pub view: Option<String>,
    /// How much of the model shows over the original in the top view, 0
    /// to 1.
    #[serde(default)]
    pub opacity: Option<f64>,
    /// Return a picture of what the screen shows (the original beside
    /// the model, as the page draws them) once the page shows the ask.
    /// It needs the page open.
    #[serde(default)]
    pub picture: bool,
}

impl ShowArgs {
    fn asks_anything(&self) -> bool {
        self.clip.is_some()
            || self.frame.is_some()
            || self.live
            || self.pictures.is_some()
            || self.view.is_some()
            || self.opacity.is_some()
            || self.picture
    }
}

/// The ask's parts, checked: only those the call set.
fn parts(home: &Path, a: &ShowArgs) -> Result<Map<String, Value>, String> {
    let mut m = Map::new();
    if a.live && (a.clip.is_some() || a.frame.is_some()) {
        return Err("live is play with no clip: give live, or a clip and frame".into());
    }
    if a.live {
        m.insert("clip".into(), Value::Null);
    }
    if let Some(c) = a.clip {
        let mech = match &a.mechanic {
            Some(x) if name_ok(x) => x.clone(),
            Some(x) => return Err(format!("no mechanic {x:?}")),
            None => open_mechanic(home, &a.game)
                .ok_or("no mechanic is open on the game's page: name the clip's mechanic")?,
        };
        let toml = home
            .join("mechanics")
            .join(&a.game)
            .join(&mech)
            .join("clips")
            .join(format!("{c:03}.toml"));
        if !toml.is_file() {
            return Err(format!("{} has no clip {c} in {mech}", a.game));
        }
        m.insert("clip".into(), json!(c));
        m.insert("mechanic".into(), json!(mech));
        m.insert("frame".into(), json!(a.frame.unwrap_or(0)));
    } else if let Some(f) = a.frame {
        m.insert("frame".into(), json!(f));
    }
    if let Some(p) = &a.pictures {
        if !name_ok(p) {
            return Err(format!(
                "pictures is `{OWN_PICTURES}` or a theme's id (got {p:?})"
            ));
        }
        m.insert("pictures".into(), json!(p));
    }
    if let Some(v) = &a.view {
        if !VIEWS.contains(&v.as_str()) {
            return Err(format!("view is side, top, diff or solo (got {v:?})"));
        }
        m.insert("view".into(), json!(v));
    }
    if let Some(o) = a.opacity {
        if !(0.0..=1.0).contains(&o) {
            return Err(format!("opacity is 0 to 1 (got {o})"));
        }
        m.insert("opacity".into(), json!(o));
    }
    if a.picture {
        m.insert("snapshot".into(), json!(true));
    }
    Ok(m)
}

/// Writes the ask (when the call asks anything) and returns what the
/// screen shows: waits a few seconds for an open page to show the ask.
pub fn show_at(home: &Path, a: &ShowArgs, wait: Duration) -> Result<Value, String> {
    let d = dir(home, &a.game)?;
    let mut asked = None;
    if a.asks_anything() {
        let m = parts(home, a)?;
        let seq = read(&d.join("screen-ask.json"))["seq"]
            .as_u64()
            .unwrap_or(0)
            + 1;
        let mut v = Value::Object(m);
        v["seq"] = json!(seq);
        v["at_ms"] = json!(now_ms());
        write(&d.join("screen-ask.json"), &v)?;
        asked = Some(v);
    }
    let open = |s: &Value| {
        s["at_ms"]
            .as_u64()
            .is_some_and(|t| now_ms().saturating_sub(t) < OPEN_WITHIN_MS)
    };
    let mut shown = read(&d.join("screen-shown.json"));
    if let Some(v) = &asked
        && open(&shown)
    {
        let seq = v["seq"].as_u64().unwrap_or(0);
        let t0 = Instant::now();
        while shown["applied"].as_u64().unwrap_or(0) < seq && t0.elapsed() < wait {
            std::thread::sleep(Duration::from_millis(100));
            shown = read(&d.join("screen-shown.json"));
        }
    }
    let page_open = open(&shown);
    let applied = asked.as_ref().map(|v| {
        page_open && shown["applied"].as_u64().unwrap_or(0) >= v["seq"].as_u64().unwrap_or(0)
    });
    let said = match (&asked, page_open, applied) {
        (_, false, _) => format!(
            "The screen page isn't open: open /mechanic/{}/screen.html on gp serve; it shows the ask when it opens.",
            a.game
        ),
        (Some(_), true, Some(false)) => {
            "The page is open and hasn't shown the ask yet (a clip or a theme can take a few seconds)."
                .to_owned()
        }
        _ => said_of(&shown),
    };
    Ok(json!({
        "game": a.game,
        "asked": asked,
        "page_open": page_open,
        "applied": applied,
        "shown": shown,
        "said": said,
    }))
}

/// What the page shows, in words.
fn said_of(s: &Value) -> String {
    let what = match s["clip"].as_u64() {
        Some(c) => format!(
            "clip {c} of {} at frame {}",
            s["mechanic"].as_str().unwrap_or("?"),
            s["frame"].as_u64().unwrap_or(0)
        ),
        None => match s["work_clip"].as_str() {
            Some(c) => format!(
                "the clip your refine works on, {c}, at frame {}",
                s["frame"].as_u64().unwrap_or(0)
            ),
            None => "live play".to_owned(),
        },
    };
    let view = match s["view"].as_str() {
        Some("top") => format!(
            "the model over the original at {:.0}%",
            s["opacity"].as_f64().unwrap_or(0.5) * 100.0
        ),
        Some("diff") => "the difference".to_owned(),
        Some("solo") => "the model alone".to_owned(),
        _ => "side by side".to_owned(),
    };
    let pics = match s["pictures"].as_str() {
        Some(OWN_PICTURES) | None => "the game's own pictures".to_owned(),
        Some(t) => format!("the theme {t}"),
    };
    let by = if s["by"] == "person" {
        " (the person's choice)"
    } else {
        ""
    };
    let error = match s["error"].as_str() {
        Some(e) => format!(" It couldn't show what you asked last: {e}."),
        None => String::new(),
    };
    format!(
        "The screen shows {what}, {view}, in {pics}{by}.{error}{}",
        model_words(s)
    )
}

/// How far behind the step the page asked for the model may say it is
/// and still count as following: its answer comes a frame after the ask,
/// and a report is taken between the two.
const MODEL_LAG_STEPS: u64 = 4;

/// What the page's report says of the model beside the original
/// (screen.js's report: `model_step`, `model_steps`, `model_asked`,
/// `model_error`): empty while it follows. On 2026-11-26 an NES game's
/// screen page played its clip in the original while the model stood at
/// its first frame, and the report said only "showing".
fn model_words(s: &Value) -> String {
    let mut out = String::new();
    if let Some(e) = s["model_error"].as_str().filter(|e| !e.is_empty()) {
        out.push_str(&format!(" The model threw: {e}."));
    }
    let asked = s["model_asked"].as_u64();
    if let Some(asked) = asked
        && asked > MODEL_LAG_STEPS
        && s["model_step"].is_null()
    {
        out.push_str(&format!(
            " The model hasn't said where it stands, though the page asked for step {asked}."
        ));
    }
    if let (Some(asked), Some(at)) = (asked, s["model_step"].as_u64())
        && asked > at + MODEL_LAG_STEPS
    {
        let of = s["model_steps"].as_u64();
        let given = match of {
            Some(n) if n < asked => format!(", and was given only {n} steps"),
            _ => String::new(),
        };
        out.push_str(&format!(
            " The model isn't following the clip: it stands at step {at} where the page asked for step {asked}{given}."
        ));
    }
    out
}

/// `screen_show`: asks the game's screen page to show a clip, a frame, a
/// theme or a view, and says what it shows.
pub fn show(config: &Config, a: ShowArgs) -> Result<Reply, String> {
    let picture = a.picture;
    let mut v = show_at(&config.home, &a, APPLY_WAIT)?;
    if !picture {
        return Ok(Reply::ok(v));
    }
    let asked = v["asked"]["seq"].as_u64().unwrap_or(0);
    let got = v["shown"]["frame_seq"].as_u64().unwrap_or(0);
    let file = frame_file(&config.home, &a.game)?;
    match std::fs::read(&file) {
        Ok(b) if got >= asked && asked > 0 => {
            let label = format!("the screen: {}", v["said"].as_str().unwrap_or(""));
            Ok(Reply::ok(v).with_image(label, b))
        }
        _ => {
            v["picture_note"] = json!(
                "no picture yet: the page hasn't sent one for this ask (it needs the screen page open); call again to read it"
            );
            Ok(Reply::ok(v))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let m = d.path().join("mechanics/rooftop");
        std::fs::create_dir_all(m.join("move/clips")).unwrap();
        std::fs::write(m.join("current"), "move\n").unwrap();
        std::fs::write(m.join("move/clips/001.toml"), "start = 4\nframes = 20\n").unwrap();
        d
    }

    fn args(v: Value) -> ShowArgs {
        serde_json::from_value(v).unwrap()
    }

    /// An ask keeps only what it set, its number goes up, and with no
    /// page open it says so and waits for nothing.
    #[test]
    fn an_ask_keeps_its_parts_and_counts() {
        let h = home();
        let v = show_at(
            h.path(),
            &args(json!({"game": "rooftop", "view": "top", "opacity": 0.25})),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(v["asked"]["seq"], 1);
        assert_eq!(v["asked"]["view"], "top");
        assert_eq!(v["asked"]["opacity"], 0.25);
        assert!(v["asked"].get("pictures").is_none());
        assert_eq!(v["page_open"], false);
        assert!(v["said"].as_str().unwrap().contains("isn't open"));
        let v = show_at(
            h.path(),
            &args(json!({"game": "rooftop", "clip": 1, "frame": 9})),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(v["asked"]["seq"], 2);
        assert_eq!(
            (v["asked"]["clip"].clone(), v["asked"]["mechanic"].clone()),
            (json!(1), json!("move"))
        );
        assert!(v["asked"].get("view").is_none());
        let v = show_at(
            h.path(),
            &args(json!({"game": "rooftop", "live": true})),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(v["asked"]["clip"], Value::Null);
        // Asking nothing reads it back and writes no ask.
        let v = show_at(h.path(), &args(json!({"game": "rooftop"})), Duration::ZERO).unwrap();
        assert_eq!(v["asked"], Value::Null);
        assert_eq!(ask_of(h.path(), "rooftop").unwrap()["seq"], 3);
    }

    /// A wrong part is refused in words, and nothing is written.
    #[test]
    fn a_wrong_ask_is_refused() {
        let h = home();
        for (a, says) in [
            (
                json!({"game": "rooftop", "view": "over"}),
                "side, top, diff or solo",
            ),
            (json!({"game": "rooftop", "opacity": 2.0}), "0 to 1"),
            (json!({"game": "rooftop", "clip": 7}), "no clip 7"),
            (json!({"game": "rooftop", "pictures": "../x"}), "theme's id"),
            (
                json!({"game": "rooftop", "live": true, "clip": 1}),
                "live is play",
            ),
            (
                json!({"game": "../rooftop", "view": "side"}),
                "a game's name",
            ),
        ] {
            let e = show_at(h.path(), &args(a), Duration::ZERO).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
        assert_eq!(ask_of(h.path(), "rooftop").unwrap(), Value::Null);
    }

    /// The page's report is what the call reads back, in words, and an
    /// open page that has applied the ask says it is shown.
    #[test]
    fn the_page_reports_what_it_shows() {
        let h = home();
        report(
            h.path(),
            "rooftop",
            &json!({"applied": 1, "clip": 1, "mechanic": "move", "frame": 9,
                    "view": "top", "opacity": 0.5, "pictures": "last-call", "by": "person"}),
        )
        .unwrap();
        let v = show_at(
            h.path(),
            &args(json!({"game": "rooftop", "view": "top"})),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(v["page_open"], true);
        assert_eq!(v["applied"], true);
        assert_eq!(
            v["said"],
            "The screen shows clip 1 of move at frame 9, the model over the original at 50%, in the theme last-call (the person's choice)."
        );
        assert!(report(h.path(), "rooftop", &json!([1])).is_err());
    }

    /// A model that stands still while the clip plays on, one given too
    /// few steps, one that never answers and one that threw are said in
    /// words; one a frame or two behind follows.
    #[test]
    fn a_model_that_stands_still_is_said() {
        let at = |step: Value, steps: Value, asked: Value, error: Value| {
            said_of(
                &json!({"work_clip": "rooftop.climb.001", "frame": 719, "view": "side",
                "pictures": "last-call", "by": "person", "model_step": step,
                "model_steps": steps, "model_asked": asked, "model_error": error}),
            )
        };
        let plain = "The screen shows the clip your refine works on, rooftop.climb.001, at frame 719, side by side, in the theme last-call (the person's choice).";
        assert_eq!(at(json!(700), json!(1400), json!(702), Value::Null), plain);
        assert_eq!(
            at(Value::Null, Value::Null, Value::Null, Value::Null),
            plain
        );
        assert_eq!(
            at(json!(0), json!(1400), json!(702), Value::Null),
            format!(
                "{plain} The model isn't following the clip: it stands at step 0 where the page asked for step 702."
            )
        );
        assert_eq!(
            at(json!(0), json!(0), json!(702), Value::Null),
            format!(
                "{plain} The model isn't following the clip: it stands at step 0 where the page asked for step 702, and was given only 0 steps."
            )
        );
        assert_eq!(
            at(Value::Null, Value::Null, json!(702), Value::Null),
            format!(
                "{plain} The model hasn't said where it stands, though the page asked for step 702."
            )
        );
        assert_eq!(
            at(
                json!(702),
                json!(1400),
                json!(702),
                json!("TypeError: x is undefined")
            ),
            format!("{plain} The model threw: TypeError: x is undefined.")
        );
    }

    /// The work file keeps the clip's window through events with none, is
    /// live while fresh, and isn't once ended.
    #[test]
    fn the_work_keeps_its_window_and_ends() {
        let h = home();
        assert_eq!(work_of(h.path(), "rooftop").unwrap(), Value::Null);
        work(
            h.path(),
            "rooftop",
            &json!({"clip": "serve-1", "start": 100, "frames": 300, "from": 140, "to": 200}),
        )
        .unwrap();
        work(
            h.path(),
            "rooftop",
            &json!({"clip": "serve-1", "start": 100, "frames": 300, "says": "round 1"}),
        )
        .unwrap();
        let v = work_of(h.path(), "rooftop").unwrap();
        assert_eq!(
            (v["from"].clone(), v["to"].clone()),
            (json!(140), json!(200))
        );
        assert_eq!(v["live"], true);
        // Another clip starts with no window.
        work(
            h.path(),
            "rooftop",
            &json!({"clip": "pour-2", "start": 9, "frames": 50}),
        )
        .unwrap();
        assert!(work_of(h.path(), "rooftop").unwrap()["from"].is_null());
        work(
            h.path(),
            "rooftop",
            &json!({"clip": "pour-2", "ended": true}),
        )
        .unwrap();
        assert_eq!(work_of(h.path(), "rooftop").unwrap()["live"], false);
        let said = said_of(&json!({"work_clip": "pour-2", "frame": 3}));
        assert!(
            said.contains("your refine works on, pour-2, at frame 3"),
            "{said}"
        );
    }

    /// GitHub issue 182: an ask for a picture asks the page for one, and
    /// the picture the page sends with its report is kept as a file, named
    /// by the ask it was for, and stays named by later reports.
    #[test]
    fn a_picture_of_the_screen_is_kept_for_the_ask_it_answers() {
        use base64::Engine as _;
        let d = home();
        let v = show_at(
            d.path(),
            &args(json!({"game": "rooftop", "picture": true})),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(v["asked"]["snapshot"], true);
        let png = gp_theme::pix::Rgba::new(2, 1).png();
        let uri = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&png)
        );
        let r = report(
            d.path(),
            "rooftop",
            &json!({"applied": 1, "frame_png": uri}),
        )
        .unwrap();
        assert_eq!(r["frame_seq"], 1);
        assert!(r.get("frame_png").is_none());
        assert_eq!(
            std::fs::read(frame_file(d.path(), "rooftop").unwrap()).unwrap(),
            png
        );
        let later = report(d.path(), "rooftop", &json!({"applied": 1})).unwrap();
        assert_eq!(later["frame_seq"], 1);
        // Anything but a PNG is refused.
        assert!(
            report(
                d.path(),
                "rooftop",
                &json!({"applied": 2, "frame_png": "data:image/png;base64,AAAA"})
            )
            .is_err()
        );
    }
}
