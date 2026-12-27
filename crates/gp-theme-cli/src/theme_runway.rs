//! Runway's API for `gp theme generate` (docs/theme-kit.md, "Generating
//! with Runway"): the key, the credits each call costs, and the calls
//! themselves, made with `curl` so gp links no TLS stack.
//!
//! The API, from https://docs.dev.runwayml.com/ and the types of the
//! `@runwayml/sdk` package (resources/text-to-image.d.ts, tasks.d.ts), read
//! 2026-11-03: `POST /v1/text_to_image` starts a task and returns its `id`;
//! `GET /v1/tasks/{id}` gives its `status` (PENDING, THROTTLED, RUNNING,
//! SUCCEEDED, FAILED, CANCELLED), `output` (URLs that expire in 24 to 48
//! hours) on success, `failure` and `failureCode` on failure, and
//! `cost.credits` once it ends. A failed task's credits are refunded except
//! for `SAFETY.INPUT.*` (errors/task-failures). HTTP 429, 502, 503 and 504
//! are retried with backoff and jitter; 400, 401, 404 and 405 are not
//! (errors/errors). A credit is $0.01 (guides/pricing).
//!
//! The key never goes on a command line, into a file gp writes, or into a
//! message: curl reads its header from standard input, and every message
//! from here passes [`Key::redact`].

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Result, bail};
use serde_json::Value;

/// The API's address. `--api` replaces it (the tests' local mock).
pub const API: &str = "https://api.dev.runwayml.com";
/// The API version every request names.
pub const VERSION: &str = "2024-11-06";
/// The keychain item `security` finds the key under.
pub const KEYCHAIN_SERVICE: &str = "game-printer-runway";
/// Dollars a credit.
pub const DOLLARS_PER_CREDIT: f64 = 0.01;

/// The API key. It has no Display, and its Debug prints no part of it.
#[derive(Clone)]
pub struct Key {
    secret: String,
    /// Where it came from, for messages: "RUNWAY_API_KEY", "the keychain",
    /// or the secrets file's path.
    pub source: String,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key(from {})", self.source)
    }
}

impl Key {
    /// A key from its text, checked to be one line of printable ASCII
    /// with no quote or backslash, so it can sit in curl's config.
    pub fn new(secret: &str, source: &str) -> Result<Self> {
        Self::of("Runway", secret, source)
    }

    /// [`Self::new`] for the key of another `service`, by its name.
    pub(crate) fn of(service: &str, secret: &str, source: &str) -> Result<Self> {
        let s = secret.trim();
        if s.len() < 8 {
            bail!("the {service} key from {source} is too short to be a key");
        }
        if !s
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
        {
            bail!(
                "the {service} key from {source} holds a character a key doesn't (a space, a quote, a backslash or a control character)"
            );
        }
        Ok(Self {
            secret: s.to_owned(),
            source: source.to_owned(),
        })
    }

    /// `text` with the key, and any bearer token, replaced by `[key]`.
    pub fn redact(&self, text: &str) -> String {
        redact(&text.replace(&self.secret, "[key]"))
    }
}

/// `text` with every bearer token replaced by `[key]`, for messages
/// written where no key is at hand.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("Bearer ") {
        out.push_str(&rest[..i + 7]);
        rest = &rest[i + 7..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
            .unwrap_or(rest.len());
        if end > 0 {
            out.push_str("[key]");
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The key, from the first of: `RUNWAY_API_KEY`, the macOS keychain
/// (`security find-generic-password -s game-printer-runway -w`), and
/// `$GP_HOME/secrets/runway`, which must be readable by its owner only.
/// `GP_RUNWAY_KEYCHAIN=0` skips the keychain.
pub fn load_key(home: &Path) -> Result<Key> {
    if let Ok(k) = std::env::var("RUNWAY_API_KEY")
        && !k.trim().is_empty()
    {
        return Key::new(&k, "RUNWAY_API_KEY");
    }
    if cfg!(target_os = "macos") && std::env::var("GP_RUNWAY_KEYCHAIN").as_deref() != Ok("0") {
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
                return Key::new(&k, "the keychain");
            }
        }
    }
    let file = secrets_file(home);
    if file.is_file() {
        return key_file("Runway", &file);
    }
    bail!(
        "no Runway API key: set RUNWAY_API_KEY, or add it to the keychain (security add-generic-password -s {KEYCHAIN_SERVICE} -a \"$USER\" -w), or write it to {} with mode 600 (docs/theme-kit.md, \"The key\")",
        file.display()
    )
}

/// The key of `service` in a secrets file, refused when others can read
/// it.
pub(crate) fn key_file(service: &str, file: &Path) -> Result<Key> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(file)?.permissions().mode();
        if mode & 0o077 != 0 {
            bail!(
                "{} can be read by others (mode {:o}); run `chmod 600 {}`",
                file.display(),
                mode & 0o777,
                file.display()
            );
        }
    }
    let k = std::fs::read_to_string(file)?;
    Key::of(service, &k, &file.display().to_string())
}

/// `$GP_HOME/secrets/runway`.
pub fn secrets_file(home: &Path) -> PathBuf {
    home.join("secrets").join("runway")
}

/// What the reference pictures a call sends add to its credits:
/// seedream5.5 charges one more a picture (a ported game theme's ledger,
/// 2026-12-04: 178 enhance calls at 1K were charged 3, 4, 5 and 6 credits
/// for 1, 2, 3 and 4 references, where [`credits`] says 2). Nothing for
/// the other models.
#[must_use]
pub fn reference_credits(model: &str, refs: usize) -> u32 {
    if model == "seedream5.5" {
        u32::try_from(refs).unwrap_or(u32::MAX)
    } else {
        0
    }
}

/// What a call costs in credits, from the pricing guide
/// (https://docs.dev.runwayml.com/guides/pricing/, 2026-11-03).
/// `gen4_image` is 5 at its 720p ratios and 8 at the others;
/// `gen4_image_turbo` is 2; `gpt_image_2` is by quality, low 1, medium 5,
/// high 20, at 1K and 2K, and 2, 11 and 41 at 4K or `auto`, times its
/// outputs. A ratio whose longer side passes 2560 is taken as 4K.
pub fn credits(model: &str, ratio: &str, quality: Option<&str>, outputs: u32) -> Result<u32> {
    let per = match model {
        "gen4_image" => {
            if GEN4_720P.contains(&ratio) {
                5
            } else {
                8
            }
        }
        "gen4_image_turbo" => 2,
        "gpt_image_2" => {
            let big = ratio == "auto" || longer_side(ratio) > 2560;
            match (quality.unwrap_or("high"), big) {
                ("low", false) => 1,
                ("low", true) => 2,
                ("medium", false) => 5,
                ("medium", true) => 11,
                ("high" | "auto", false) => 20,
                ("high" | "auto", true) => 41,
                (q, _) => bail!("gpt_image_2 has no quality `{q}` (low, medium, high, auto)"),
            }
        }
        // 1K and 2K tiers, 2026-11-28 (4K is dearer and never asked for).
        "nano_banana_2.1" => {
            if longer_side(ratio) > 1600 {
                6
            } else {
                4
            }
        }
        "seedream5.5" => {
            if longer_side(ratio) > 1600 || ratio == "auto_2k" {
                4
            } else {
                2
            }
        }
        "gemini_image3.1_flash" => {
            if longer_side(ratio) > 1600 {
                11
            } else {
                7
            }
        }
        m => bail!(
            "no price for model `{m}` (gen4_image, gen4_image_turbo, gpt_image_2, nano_banana_2.1, seedream5.5, gemini_image3.1_flash)"
        ),
    };
    Ok(per * outputs.max(1))
}

fn longer_side(ratio: &str) -> u32 {
    ratio
        .split(':')
        .filter_map(|n| n.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
}

const GEN4_720P: [&str; 6] = [
    "1280:720", "720:1280", "720:720", "960:720", "720:960", "1680:720",
];

/// Each model's ratios (the SDK's literals), prompt limit and reference
/// limit.
pub fn ratios(model: &str) -> &'static [&'static str] {
    match model {
        "gen4_image" | "gen4_image_turbo" => &[
            "1024:1024",
            "1080:1080",
            "1168:880",
            "1360:768",
            "1440:1080",
            "1080:1440",
            "1808:768",
            "1920:1080",
            "1080:1920",
            "2112:912",
            "1280:720",
            "720:1280",
            "720:720",
            "960:720",
            "720:960",
            "1680:720",
        ],
        "gpt_image_2" => &[
            "2048:880",
            "1920:1088",
            "1920:1280",
            "1920:1440",
            "1920:1536",
            "1920:1920",
            "1536:1920",
            "1440:1920",
            "1280:1920",
            "1088:1920",
            "2912:1248",
            "2560:1440",
            "2560:1712",
            "2560:1920",
            "2560:2048",
            "2560:2560",
            "2048:2560",
            "1920:2560",
            "1712:2560",
            "1440:2560",
            "3840:1648",
            "3840:2160",
            "3504:2336",
            "3264:2448",
            "3200:2560",
            "2880:2880",
            "2560:3200",
            "2448:3264",
            "2336:3504",
            "2160:3840",
            "auto",
        ],
        // From the API's OpenAPI spec (docs.dev.runwayml.com/openapi.json),
        // 2026-11-28.
        "nano_banana_2.1" => &[
            "1024:1024",
            "848:1264",
            "1264:848",
            "896:1200",
            "1200:896",
            "928:1152",
            "1152:928",
            "768:1376",
            "1376:768",
            "1584:672",
            "512:2064",
            "2064:512",
            "352:2928",
            "2928:352",
            "2048:2048",
            "1696:2528",
            "2528:1696",
            "1792:2400",
            "2400:1792",
            "1856:2304",
            "2304:1856",
            "1536:2752",
            "2752:1536",
            "3168:1344",
            "1024:4128",
            "4128:1024",
            "704:5856",
            "5856:704",
            "4096:4096",
            "3392:5056",
            "5056:3392",
            "3584:4800",
            "4800:3584",
            "3712:4608",
            "4608:3712",
            "3072:5504",
            "5504:3072",
            "6336:2688",
            "2048:8256",
            "8256:2048",
            "1408:11712",
            "11712:1408",
        ],
        "seedream5.5" => &[
            "1024:1024",
            "1152:864",
            "864:1152",
            "1424:800",
            "800:1424",
            "1248:832",
            "832:1248",
            "1568:672",
            "1536:1536",
            "1792:1344",
            "1344:1792",
            "2048:1152",
            "1152:2048",
            "1872:1248",
            "1248:1872",
            "2352:1008",
            "2048:2048",
            "2368:1776",
            "1776:2368",
            "2816:1584",
            "1584:2816",
            "2496:1664",
            "1664:2496",
            "3136:1344",
            "auto_1k",
            "auto_1.5k",
            "auto_2k",
        ],
        "gemini_image3.1_flash" => &[
            "512:512",
            "416:624",
            "624:416",
            "432:592",
            "592:432",
            "448:576",
            "576:448",
            "384:672",
            "672:384",
            "768:336",
            "256:1024",
            "1024:256",
            "176:1408",
            "1408:176",
            "1024:1024",
            "832:1248",
            "1248:832",
            "864:1184",
            "1184:864",
            "896:1152",
            "1152:896",
            "768:1344",
            "1344:768",
            "1536:672",
            "512:2048",
            "2048:512",
            "352:2816",
            "2816:352",
            "2048:2048",
            "1696:2528",
            "2528:1696",
            "1792:2400",
            "2400:1792",
            "1856:2304",
            "2304:1856",
            "1536:2752",
            "2752:1536",
            "3168:1344",
            "1024:4096",
            "4096:1024",
            "704:5632",
            "5632:704",
            "4096:4096",
            "3392:5056",
            "5056:3392",
            "3584:4800",
            "4800:3584",
            "3712:4608",
            "4608:3712",
            "3072:5504",
            "5504:3072",
            "6336:2688",
            "2048:8192",
            "8192:2048",
            "1408:11264",
            "11264:1408",
        ],
        _ => &[],
    }
}

/// The longest prompt a model takes (UTF-16 units for Gen-4). seedream5.5
/// takes 4,000: the service answered a longer one with HTTP 400,
/// "promptText: Too big: expected string to have <=4000 characters"
/// (GitHub issue 108, 2026-12-02).
pub fn prompt_limit(model: &str) -> usize {
    match model {
        "gpt_image_2" | "nano_banana_2.1" | "gemini_image3.1_flash" => 32_000,
        "seedream5.5" => 4000,
        _ => 1000,
    }
}

/// Why the service rejected a request, from its reply: the status, then
/// each issue of the body with the field it names (`promptText: Too big:
/// expected string to have <=4000 characters`), else the body's `error`,
/// else the start of the body as it came.
pub fn refusal(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let issues: Vec<String> = v["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let msg = i["message"].as_str()?;
            let path: Vec<String> = i["path"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned))
                .collect();
            Some(if path.is_empty() {
                msg.to_owned()
            } else {
                format!("{}: {msg}", path.join("."))
            })
        })
        .collect();
    let why = if !issues.is_empty() {
        issues.join("; ")
    } else if let Some(e) = v["error"].as_str().filter(|e| !e.is_empty()) {
        e.to_owned()
    } else {
        body.trim().chars().take(300).collect()
    };
    format!("HTTP {status}: {why}")
}

/// The most reference images a model takes, and the fewest it needs.
pub fn reference_limits(model: &str) -> (usize, usize) {
    match model {
        "gpt_image_2" => (0, 16),
        "nano_banana_2.1" | "gemini_image3.1_flash" => (0, 14),
        "seedream5.5" => (0, 10),
        "gen4_image_turbo" => (1, 3),
        _ => (0, 3),
    }
}

/// The model's ratio nearest an aspect (width over height), within the
/// sizes that cost the least.
pub fn nearest_ratio(model: &str, w: u32, h: u32) -> String {
    let want = f64::from(w.max(1)) / f64::from(h.max(1));
    let mut best: Option<(f64, u32, &str)> = None;
    for r in ratios(model) {
        let mut it = r.split(':').filter_map(|n| n.parse::<u32>().ok());
        let (Some(a), Some(b)) = (it.next(), it.next()) else {
            continue;
        };
        let d = (f64::from(a) / f64::from(b) / want).ln().abs();
        let side = a.max(b);
        // Within 2% of the best aspect, the smaller size wins.
        let better = match best {
            None => true,
            Some((bd, bs, _)) => d + 0.02 < bd || (d < bd + 0.02 && side < bs),
        };
        if better {
            best = Some((d, side, r));
        }
    }
    best.map(|b| b.2.to_owned())
        .unwrap_or_else(|| "1024:1024".into())
}

/// A tag the API accepts in `referenceImages`: a letter, then letters,
/// digits or underscores, 3 to 16 in all.
pub fn valid_tag(tag: &str) -> bool {
    let b = tag.as_bytes();
    (3..=16).contains(&b.len())
        && b[0].is_ascii_alphabetic()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// A model of `POST /v1/image_to_video` gp can ask for a pose's clip
/// (`gp theme pose clip`; GitHub issue 379). The API has some 35; these are
/// the ones that take a still as the first frame, a square picture and no
/// sound, for the least credits (docs/theme-kit.md, "A pose's clip from a
/// video", lists the rest). From the API's OpenAPI spec
/// (docs.dev.runwayml.com/openapi.json) and the pricing guide, read
/// 2026-12-24. gp has made no paid call to any of them yet.
#[derive(Debug, Clone, Copy)]
pub struct VideoModel {
    pub id: &'static str,
    /// The fewest and most seconds of a call, in whole seconds.
    pub seconds: (u32, u32),
    /// The sizes it takes, each with its credits a second.
    pub ratios: &'static [(&'static str, u32)],
    /// The longest prompt.
    pub prompt: usize,
    /// Takes the last frame too, so a loop can be asked to end where it
    /// starts.
    pub last: bool,
    /// Takes `audio`, which is on, and dearer or not, unless it is said.
    pub audio: bool,
    pub seed: bool,
    /// Driven by a video (`POST /v1/video_to_video`, `--move`): its
    /// ratios' numbers are tenths of a credit a second, and this is the
    /// fewest credits a call is charged ([`driven_credits`]).
    pub driven: Option<u32>,
}

pub const VIDEO_MODELS: [VideoModel; 6] = [
    VideoModel {
        id: "gen4_turbo",
        seconds: (2, 10),
        ratios: &[
            ("960:960", 5),
            ("1280:720", 5),
            ("720:1280", 5),
            ("1104:832", 5),
            ("832:1104", 5),
            ("1584:672", 5),
        ],
        prompt: 1000,
        last: false,
        audio: false,
        seed: true,
        driven: None,
    },
    VideoModel {
        id: "gen4.5",
        seconds: (2, 10),
        ratios: &[
            ("960:960", 12),
            ("1280:720", 12),
            ("720:1280", 12),
            ("1104:832", 12),
            ("832:1104", 12),
            ("1584:672", 12),
        ],
        prompt: 1000,
        last: false,
        audio: false,
        seed: true,
        driven: None,
    },
    VideoModel {
        id: "kling3.0_standard",
        seconds: (3, 15),
        ratios: &[("960:960", 9), ("1280:720", 9), ("720:1280", 9)],
        prompt: 2500,
        last: true,
        audio: true,
        seed: false,
        driven: None,
    },
    VideoModel {
        id: "seedance2_mini",
        seconds: (4, 15),
        ratios: &[
            ("640:640", 7),
            ("752:560", 7),
            ("560:752", 7),
            ("864:496", 7),
            ("496:864", 7),
            ("960:960", 15),
            ("1112:834", 15),
            ("834:1112", 15),
            ("1280:720", 15),
            ("720:1280", 15),
        ],
        prompt: 10_000,
        last: true,
        audio: true,
        seed: true,
        driven: None,
    },
    // The two a move drives (`POST /v1/video_to_video`), from the API's
    // docs read 2026-12-26: neither takes a seed. The prompt's limit is
    // not known, so kling3.0_standard's is held to.
    VideoModel {
        id: "kling_4",
        seconds: (3, 30),
        ratios: &[
            ("720:1280", 94),
            ("1280:720", 94),
            ("940:940", 94),
            ("1080:1920", 141),
            ("1920:1080", 141),
            ("1440:1440", 141),
        ],
        prompt: 2500,
        last: false,
        audio: false,
        seed: false,
        driven: Some(0),
    },
    // Its price at 1080p is not known, so gp asks for 720p alone.
    VideoModel {
        id: "kling_4_flash",
        seconds: (3, 20),
        ratios: &[("720:1280", 63), ("1280:720", 63), ("940:940", 63)],
        prompt: 2500,
        last: false,
        audio: false,
        seed: false,
        driven: Some(29),
    },
];

/// What a call a video drives costs in credits (the pricing guide, read
/// 2026-12-26): `tenths` of a credit for each second of the output, and
/// the same again for each second of the longer of the driver and the
/// output, rounded up to a whole credit, and `least` at the least.
/// kling_4 at 720p is 9.4 and 9.4, so 3 seconds from a 3 second driver
/// are 57: what the first such call was estimated at and charged.
#[must_use]
pub fn driven_credits(tenths: u32, least: u32, seconds: u32, driver: f64) -> u32 {
    let out = f64::from(seconds);
    let all = f64::from(tenths) * (out + driver.max(out)) / 10.0;
    // A hair over a whole credit is arithmetic, not a charge.
    ((all - 1e-6).ceil() as u32).max(least)
}

/// The ids of [`VIDEO_MODELS`], as the command's choices.
pub const VIDEO_IDS: [&str; 6] = [
    VIDEO_MODELS[0].id,
    VIDEO_MODELS[1].id,
    VIDEO_MODELS[2].id,
    VIDEO_MODELS[3].id,
    VIDEO_MODELS[4].id,
    VIDEO_MODELS[5].id,
];

/// One video call, worked out and not sent: from a still
/// (image-to-video), or driven by a move's video (video-to-video).
#[derive(Debug, Clone)]
pub struct VideoCall {
    pub model: &'static VideoModel,
    pub ratio: &'static str,
    pub seconds: u32,
    pub prompt: String,
    pub seed: Option<u64>,
    pub credits: u32,
}

impl VideoCall {
    /// Checks a call against its model. `ratio` left out is the model's
    /// first, and `seconds` its fewest.
    pub fn new(
        model: &str,
        ratio: Option<&str>,
        seconds: Option<u32>,
        prompt: String,
        seed: Option<u64>,
    ) -> Result<Self> {
        Self::checked(model, ratio, seconds, prompt, seed, None)
    }

    /// [`Self::new`] for a call a move drives: `driver` is the length in
    /// seconds of the video sent with it.
    pub fn driven(
        model: &str,
        ratio: Option<&str>,
        seconds: Option<u32>,
        prompt: String,
        driver: f64,
    ) -> Result<Self> {
        Self::checked(model, ratio, seconds, prompt, None, Some(driver))
    }

    fn checked(
        model: &str,
        ratio: Option<&str>,
        seconds: Option<u32>,
        prompt: String,
        seed: Option<u64>,
        driver: Option<f64>,
    ) -> Result<Self> {
        let Some(m) = VIDEO_MODELS.iter().find(|m| m.id == model) else {
            bail!("no video model `{model}`: {}", VIDEO_IDS.join(", "));
        };
        let by = |d: bool| {
            VIDEO_MODELS
                .iter()
                .filter(|m| m.driven.is_some() == d)
                .map(|m| m.id)
                .collect::<Vec<_>>()
                .join(", ")
        };
        match (m.driven, driver) {
            (Some(_), None) => bail!(
                "{model} is driven by a move's video (--move NAME): a call from words alone is one of {}",
                by(false)
            ),
            (None, Some(_)) => bail!("{model} takes no video to drive it: one of {}", by(true)),
            _ => {}
        }
        let Some((ratio, each)) = m
            .ratios
            .iter()
            .find(|(r, _)| ratio.is_none_or(|x| x == *r))
            .copied()
        else {
            bail!(
                "{model} makes no video of {}: {}",
                ratio.unwrap_or_default(),
                m.ratios
                    .iter()
                    .map(|(r, _)| *r)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        let seconds = seconds.unwrap_or(m.seconds.0);
        if !(m.seconds.0..=m.seconds.1).contains(&seconds) {
            bail!(
                "{model} makes {} to {} seconds, not {seconds}",
                m.seconds.0,
                m.seconds.1
            );
        }
        let long = prompt.encode_utf16().count();
        if long > m.prompt {
            bail!(
                "the prompt is {long} characters and {model} takes {}: say it in fewer words",
                m.prompt
            );
        }
        if seed.is_some() && !m.seed {
            bail!("{model} takes no seed");
        }
        Ok(Self {
            model: m,
            ratio,
            seconds,
            prompt,
            seed,
            credits: match (m.driven, driver) {
                (Some(least), Some(d)) => driven_credits(each, least, seconds, d),
                _ => each * seconds,
            },
        })
    }

    /// The width and height of its frames.
    pub fn size(&self) -> (u32, u32) {
        let mut n = self.ratio.split(':').filter_map(|n| n.parse().ok());
        (n.next().unwrap_or(1), n.next().unwrap_or(1))
    }

    /// The request's body. `still` is the first frame as a data URI, the
    /// last one too for a loop on a model that takes it.
    pub fn body(&self, still: &str, looped: bool) -> Value {
        let mut images = vec![serde_json::json!({"uri": still, "position": "first"})];
        if looped && self.model.last {
            images.push(serde_json::json!({"uri": still, "position": "last"}));
        }
        let mut b = serde_json::json!({
            "model": self.model.id,
            "promptText": self.prompt,
            "promptImage": images,
            "ratio": self.ratio,
            "duration": self.seconds,
        });
        if self.model.audio {
            b["audio"] = Value::Bool(false);
        }
        if let Some(s) = self.seed {
            b["seed"] = s.into();
        }
        b
    }

    /// The path the call is posted to.
    #[must_use]
    pub fn path(&self) -> &'static str {
        if self.model.driven.is_some() {
            "/v1/video_to_video"
        } else {
            "/v1/image_to_video"
        }
    }

    /// The request's body of a call a move drives: `video` is the driver
    /// and `references` its pictures in order, the character's still
    /// first, each a data URI.
    #[must_use]
    pub fn driven_body(&self, video: &str, references: &[&str]) -> Value {
        let references: Vec<Value> = references
            .iter()
            .map(|uri| serde_json::json!({"uri": uri}))
            .collect();
        serde_json::json!({
            "model": self.model.id,
            "videoUri": video,
            "promptText": self.prompt,
            "references": references,
            "ratio": self.ratio,
            "duration": self.seconds,
        })
    }
}

/// An HTTP reply: the status and the body.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
    /// 429 and the 5xx the API names as load shedding: try again later.
    pub fn retryable(&self) -> bool {
        matches!(self.status, 0 | 429 | 500 | 502 | 503 | 504)
    }
}

/// The client: the API's address and the key.
pub struct Client {
    pub api: String,
    key: Key,
}

impl Client {
    pub fn new(api: &str, key: Key) -> Self {
        Self {
            api: api.trim_end_matches('/').to_owned(),
            key,
        }
    }

    pub fn redact(&self, text: &str) -> String {
        self.key.redact(text)
    }

    /// One request. `body` is a file holding the JSON to send. The key
    /// goes to curl on its standard input, never in its arguments.
    pub fn request(&self, method: &str, path: &str, body: Option<&Path>) -> Result<Reply> {
        let url = format!("{}{}", self.api, path);
        let mut more = format!("header = \"X-Runway-Version: {VERSION}\"\n");
        if let Some(b) = body {
            more.push_str("header = \"Content-Type: application/json\"\n");
            more.push_str(&format!("data-binary = \"@{}\"\n", curl_quote(b)));
        }
        send(&self.key, method, &url, &more, 120)
    }
}

/// One request with `key` as its bearer token, made with curl in at most
/// `seconds`. `more` is further lines of curl's config: headers, a body,
/// a form's fields. The key goes to curl on its standard input with
/// them, never in its arguments, and the reply's text passes
/// [`Key::redact`].
pub(crate) fn send(key: &Key, method: &str, url: &str, more: &str, seconds: u32) -> Result<Reply> {
    let config = format!("header = \"Authorization: Bearer {}\"\n{more}", key.secret);
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", &seconds.to_string()])
        .args(["--connect-timeout", "20", "-X", method, "--config", "-"])
        .args(["-w", "\n%{http_code}", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("running curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = match text.rfind('\n') {
        Some(i) => (text[..i].to_owned(), text[i + 1..].trim().to_owned()),
        None => (String::new(), text.trim().to_owned()),
    };
    let status = code.parse::<u16>().unwrap_or(0);
    if status == 0 {
        // curl couldn't reach the API: a retryable reply with its words.
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Ok(Reply {
            status: 0,
            body: key.redact(&err),
        });
    }
    Ok(Reply {
        status,
        body: key.redact(&body),
    })
}

/// A path as curl's config quotes it.
pub(crate) fn curl_quote(p: &Path) -> String {
    p.display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

/// Downloads an output URL to a file, with no key (the URLs are signed).
pub fn download(url: &str, to: &Path) -> Result<()> {
    let out = Command::new("curl")
        .args(["-sS", "-f", "--max-time", "300", "-o"])
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        bail!(
            "downloading a result: {}",
            redact(String::from_utf8_lossy(&out.stderr).trim())
        );
    }
    Ok(())
}

/// Whether a failed task may be tried again, by its failure code
/// (errors/task-failures): a safety refusal or an unusable input is
/// final; an internal or third-party failure is not.
pub fn failure_retryable(code: Option<&str>) -> bool {
    match code {
        None => true,
        Some(c) => {
            c == "INTERNAL"
                || c.starts_with("INTERNAL.")
                || c == "INPUT_PREPROCESSING.INTERNAL"
                || c == "THIRD_PARTY.UNAVAILABLE"
        }
    }
}

/// Whether a failure code keeps its credits (only `SAFETY.INPUT.*`).
pub fn failure_charged(code: Option<&str>) -> bool {
    code.is_some_and(|c| c.starts_with("SAFETY.INPUT"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_follow_the_pricing_guide() {
        assert_eq!(credits("gen4_image", "1920:1080", None, 1).unwrap(), 8);
        assert_eq!(credits("gen4_image", "1280:720", None, 1).unwrap(), 5);
        assert_eq!(
            credits("gen4_image_turbo", "1024:1024", None, 1).unwrap(),
            2
        );
        assert_eq!(
            credits("gpt_image_2", "1920:1920", Some("high"), 1).unwrap(),
            20
        );
        assert_eq!(
            credits("gpt_image_2", "2880:2880", Some("high"), 1).unwrap(),
            41
        );
        assert_eq!(credits("gpt_image_2", "auto", Some("low"), 1).unwrap(), 2);
        assert_eq!(
            credits("gpt_image_2", "1920:1920", Some("medium"), 2).unwrap(),
            10
        );
        assert!(credits("gen4_aleph", "1024:1024", None, 1).is_err());
        assert!(credits("gpt_image_2", "1920:1920", Some("ultra"), 1).is_err());
    }

    /// GitHub issue 379: what a clip costs, and what its call would send.
    #[test]
    fn a_video_call_is_held_to_its_model_and_priced() {
        let c = |m: &str, r: Option<&str>, s: Option<u32>| {
            VideoCall::new(m, r, s, "he waves".into(), None)
        };
        assert_eq!(c("gen4_turbo", None, Some(5)).unwrap().credits, 25);
        assert_eq!(c("gen4.5", None, None).unwrap().credits, 24);
        assert_eq!(c("kling3.0_standard", None, None).unwrap().credits, 27);
        let k = c("seedance2_mini", None, None).unwrap();
        assert_eq!((k.credits, k.size()), (28, (640, 640)));
        assert_eq!(
            c("seedance2_mini", Some("960:960"), None).unwrap().credits,
            60
        );
        assert!(c("gen4_turbo", None, Some(11)).is_err());
        assert!(c("gen4_turbo", Some("640:640"), None).is_err());
        assert!(c("gen4_image", None, None).is_err());
        assert!(VideoCall::new("gen4_turbo", None, None, "x".repeat(1001), None).is_err());
        // A call a move drives: 9.4 credits a second of the output and of
        // the longer of the two, rounded up, and a model's least.
        let d = VideoCall::driven("kling_4", None, Some(3), "he waves".into(), 3.0).unwrap();
        assert_eq!(
            (d.credits, d.ratio, d.path()),
            (57, "720:1280", "/v1/video_to_video")
        );
        assert_eq!(driven_credits(141, 0, 3, 5.0), 113);
        assert_eq!(driven_credits(63, 29, 2, 2.0), 29);
        assert!(c("kling_4", None, None).is_err());
        assert!(VideoCall::driven("gen4_turbo", None, None, String::new(), 3.0).is_err());
        assert!(VideoCall::driven("kling_4_flash", None, Some(21), String::new(), 3.0).is_err());
        let b = k.body("data:x", true);
        assert_eq!(
            b,
            serde_json::json!({
                "model": "seedance2_mini", "promptText": "he waves",
                "promptImage": [
                    {"uri": "data:x", "position": "first"},
                    {"uri": "data:x", "position": "last"}
                ],
                "ratio": "640:640", "duration": 4, "audio": false
            })
        );
        // A model with no last frame is sent the first alone.
        let b = c("gen4_turbo", None, None).unwrap().body("data:x", true);
        assert_eq!(b["promptImage"].as_array().unwrap().len(), 1);
        assert!(b.get("audio").is_none());
    }

    #[test]
    fn a_key_never_shows() {
        let k = Key::new("key_abcdef0123456789", "test").unwrap();
        assert_eq!(format!("{k:?}"), "Key(from test)");
        assert_eq!(
            k.redact("401: key_abcdef0123456789 is not valid"),
            "401: [key] is not valid"
        );
        assert_eq!(
            redact("header Authorization: Bearer sk-anything, then"),
            "header Authorization: Bearer [key], then"
        );
        assert!(Key::new("has space inside", "t").is_err());
        assert!(Key::new("quote\"inside1", "t").is_err());
        assert!(Key::new("short", "t").is_err());
    }

    #[test]
    fn a_secrets_file_others_can_read_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let f = secrets_file(tmp.path());
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "key_from_file_0123\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
            let e = key_file("Runway", &f).unwrap_err().to_string();
            assert!(e.contains("chmod 600"), "{e}");
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
            let k = key_file("Runway", &f).unwrap();
            assert!(k.source.ends_with("runway"));
            assert!(!format!("{k:?}").contains("key_from_file"));
        }
    }

    /// GitHub issue 108: the service takes 4,000 characters for
    /// seedream5.5, and its reply to a longer prompt is read for its reason.
    #[test]
    fn seedream_takes_four_thousand_characters_and_a_refusal_gives_the_services_reason() {
        assert_eq!(prompt_limit("seedream5.5"), 4000);
        assert_eq!(prompt_limit("gpt_image_2"), 32_000);
        assert_eq!(prompt_limit("gen4_image"), 1000);
        let body = r#"{"error":"Validation of body failed","issues":[{"origin":"string","code":"too_big","maximum":4000,"inclusive":true,"path":["promptText"],"message":"Too big: expected string to have <=4000 characters"}]}"#;
        assert_eq!(
            refusal(400, body),
            "HTTP 400: promptText: Too big: expected string to have <=4000 characters"
        );
        assert_eq!(
            refusal(400, r#"{"error":"No such model"}"#),
            "HTTP 400: No such model"
        );
        assert_eq!(refusal(413, "too large\n"), "HTTP 413: too large");
    }

    #[test]
    fn ratios_and_tags() {
        assert_eq!(nearest_ratio("gen4_image", 256, 240), "720:720");
        assert_eq!(nearest_ratio("gen4_image", 1920, 1080), "1280:720");
        assert_eq!(nearest_ratio("gpt_image_2", 1000, 1000), "1920:1920");
        assert!(valid_tag("style"));
        assert!(valid_tag("hero_2"));
        assert!(!valid_tag("ab"));
        assert!(!valid_tag("2hero"));
        assert!(!valid_tag("sheet-entity"));
        assert!(failure_retryable(Some("INTERNAL.BAD_OUTPUT.01")));
        assert!(!failure_retryable(Some("SAFETY.INPUT.TEXT")));
        assert!(failure_charged(Some("SAFETY.INPUT.TEXT")));
        assert!(!failure_charged(Some("INTERNAL")));
    }
}
