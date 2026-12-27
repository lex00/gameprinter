//! The rebuild played live on the mechanic page: the interpreter preview of
//! the game's model (docs/web.md; scripts/web/build-preview.sh), in control
//! mode in a frame the page drives (`files=here`, so it reads the build
//! beside it rather than the browser's store). The page plays the original
//! in gp_play.wasm and hands the model each frame the original read the
//! pad, so both take the same presses (PLAY THE REBUILD), or plays the model
//! alone from its own start (FREE PLAY). The model starts from the
//! original's state where the person asks, through the state mapping, as
//! `gp interp translate` starts it.
//!
//! Ported from game-printer's mechanic/live.rs. The model is the game's in
//! the games checkout (games/GAME), not a template in the tool's repo, and a
//! game with hooks plays its module (`--module`, or
//! `$GP_HOME/work/modules/GAME.wasm`), copied into the build as
//! module.wasm, which the preview loads in place of its own interpreter.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context as _, Result, bail};
use base64::Engine as _;
use serde_json::{Value, json};

use super::http::Response;
use super::review::Rebuild;
use gp_evidence::Paths;
use gp_interp::mapping::Mapping;

/// Where the preview is built: the model's, shared, so nothing private.
/// Two slots, `a` and `b`: the page plays the one `current` names while a
/// newer build goes into the other, which then becomes current.
pub(crate) fn out_dir(paths: &Paths, game: &str) -> PathBuf {
    paths.home.join("work").join("mechanic-preview").join(game)
}

fn current(paths: &Paths, game: &str) -> PathBuf {
    let out = out_dir(paths, game);
    match std::fs::read_to_string(out.join("current"))
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some(slot @ ("a" | "b")) => out.join(slot),
        _ => out.join("a"),
    }
}

fn spare(paths: &Paths, game: &str) -> (PathBuf, &'static str) {
    let out = out_dir(paths, game);
    let slot = if current(paths, game).ends_with("a") && built(&out.join("a")) {
        "b"
    } else {
        "a"
    };
    (out.join(slot), slot)
}

/// Whether the game's preview has been built once, so its files can be served.
pub(crate) fn is_built(paths: &Paths, game: &str) -> bool {
    built(&current(paths, game))
}

pub(crate) fn built(dir: &Path) -> bool {
    dir.join("gp_web.wasm").is_file() && dir.join("bundle.json").is_file()
}

/// The crates the preview's module is built from (`crates/gp-web` and the
/// workspace crates it depends on), so a change to how a picture is picked
/// or drawn makes the build stale as a model change does.
const PREVIEW_CRATES: &[&str] = &[
    "gp-web",
    "gp-web-board",
    "gp-controls",
    "gp-look",
    "gp-arcade",
    "gp-assets",
    "gp-exts",
    "gp-interp",
    "gp-model",
    "gp-present",
    "gp-runtime",
    "gp-sim",
    "gp-sound",
];

/// The checkout's list of the page's own files, in scripts/web/page: one
/// name a line, `#` for a comment. build-preview.sh copies each into a
/// build, and gp serve serves each from the checkout rather than the build,
/// so a build made before a fix to one still runs it. Read at serve time,
/// so a file the checkout adds is served from it with the scripts beside it:
/// a list compiled into gp served a new theme-files.js from a build older
/// than the checkout's preview.js, which imported a name that build's had
/// not (2026-12-08: "does not provide an export named 'readPieces'").
pub(crate) const PAGE_LIST: &str = "scripts.txt";

/// The page's own files in the checkout's page folder `page`: those
/// [`PAGE_LIST`] names, and every script preview.js imports, directly or
/// through another ([`imports_of`]).
pub(crate) fn page_scripts(page: &Path) -> std::collections::BTreeSet<String> {
    let mut set: std::collections::BTreeSet<String> = std::fs::read_to_string(page.join(PAGE_LIST))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect();
    set.extend(imports_of(page, "preview.js"));
    set
}

/// The scripts of the page folder `from` imports (`import ... from
/// "./NAME.js"`, `import "./NAME.js"`), and those they import, by name. A
/// script loaded with `import("./NAME.js")` is left out: it is loaded only
/// where it is wanted (preview.js's lift.js and install.js are the public
/// page's, scripts/web/public, and gp serve's page never asks for them).
pub(crate) fn imports_of(page: &Path, from: &str) -> std::collections::BTreeSet<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut todo = vec![from.to_owned()];
    while let Some(f) = todo.pop() {
        let Ok(text) = std::fs::read_to_string(page.join(&f)) else {
            continue;
        };
        for name in imported(&text) {
            if seen.insert(name.clone()) {
                todo.push(name);
            }
        }
    }
    seen
}

/// The names of the page's own scripts a script's text imports: a
/// relative name of this folder after `from ` or `import `.
fn imported(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for q in ['"', '\'', '`'] {
        for lead in ["from ", "import "] {
            let pat = format!("{lead}{q}./");
            let mut rest = text;
            while let Some(i) = rest.find(&pat) {
                rest = &rest[i + pat.len()..];
                let Some(end) = rest.find(q) else {
                    break;
                };
                let name = &rest[..end];
                if !name.contains('/')
                    && (name.ends_with(".js") || name.ends_with(".mjs"))
                    && !out.iter().any(|n: &String| n == name)
                {
                    out.push(name.to_owned());
                }
            }
        }
    }
    out
}

/// The scripts the checkout's preview.js imports (in `page`) that neither
/// `page` nor the build `built` has: the page can't start.
pub(crate) fn missing_scripts(page: &Path, built: &Path) -> Vec<String> {
    imports_of(page, "preview.js")
        .into_iter()
        .filter(|n| !page.join(n).is_file() && !built.join(n).is_file())
        .collect()
}

/// For `gp loop health`: each game's preview build that the page can't
/// start, since the checkout `repo`'s preview.js imports a script neither
/// the checkout nor the build has, in words.
pub(crate) fn page_problems(paths: &Paths, repo: &Path) -> Vec<String> {
    let page = source(repo).join("scripts/web/page");
    let mut out = Vec::new();
    let Ok(games) = std::fs::read_dir(paths.home.join("work").join("mechanic-preview")) else {
        return out;
    };
    let mut games: Vec<String> = games
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    games.sort();
    for game in games {
        let built = current(paths, &game);
        if !self::built(&built) {
            continue;
        }
        let missing = missing_scripts(&page, &built);
        if !missing.is_empty() {
            out.push(format!(
                "{game}'s game page can't start: {}'s preview.js imports {}, which neither {} nor the preview build {} has. Pull or restore the checkout's file{}",
                repo.display(),
                missing.join(", "),
                page.display(),
                built.display(),
                if missing.len() == 1 { "" } else { "s" }
            ));
        }
    }
    out
}

/// The gameprinter checkout the preview is built from and its page
/// scripts are served from: the person's own, the one `repo` is a
/// worktree of ([`crate::serve::runner::tools_checkout`]), on its branch,
/// as `gp theme look play` builds its page from the checkout it runs in.
/// A published gp's `repo` can be a worktree on another commit (until
/// 2026-12-17 the tool gate's tree, whose HEAD each gate try moved): built
/// from it, the screen page played whatever code the last try held. On 2026-11-29 the owner's
/// theme drew its colour-bank pictures (`NAME@BANK`) and the bartender's
/// parts on theme look play's page, built from their branch, while the
/// screen page's board, built from a tree without that branch's board
/// code, drew the originals (row screen-page-banked-pictures).
fn source(repo: &Path) -> PathBuf {
    crate::serve::runner::tools_checkout(repo)
}

/// What a build is made from, by content: the model, its mapping and
/// profiles, its ext crate, its module, the lifted assets, the preview's
/// crates and the build script. Nothing about where or when the files were
/// written, so a checkout brought to a new tip with the same content keeps
/// its build.
fn content_key(paths: &Paths, repo: &Path, rb: &Rebuild) -> String {
    let dir = &rb.game;
    let mut h = blake3::Hasher::new();
    for c in PREVIEW_CRATES {
        h.update(c.as_bytes());
        add_dir(&mut h, &repo.join("crates").join(c), &["target"]);
    }
    for f in ["Cargo.lock", "scripts/web/build-preview.sh"] {
        h.update(f.as_bytes());
        h.update(&std::fs::read(repo.join(f)).unwrap_or_default());
    }
    for (f, text) in gp_model::parts::Files::read(dir)
        .map(|f| f.files)
        .unwrap_or_default()
    {
        h.update(f.as_bytes());
        h.update(text.as_bytes());
    }
    for f in ["mapping.toml", "profiles.toml"] {
        h.update(f.as_bytes());
        h.update(&std::fs::read(dir.join(f)).unwrap_or_default());
    }
    add_dir(&mut h, &dir.join("ext"), &["target"]);
    if let Some(m) = &rb.module_now() {
        h.update(b"module");
        h.update(&std::fs::read(m).unwrap_or_default());
    }
    if let Some(a) = &rb.assets {
        h.update(b"set assets");
        add_dir(&mut h, a, &[]);
    } else if let Some(src) = gp_model::parts::read(dir)
        .ok()
        .and_then(|m| m.model.source.clone())
    {
        add_dir(
            &mut h,
            &paths.home.join("work").join("assets").join(src),
            &[],
        );
    }
    h.finalize().to_hex().to_string()
}

/// Every file under `root` (but the top folders in `skip`), by its path
/// there and its bytes, in a fixed order.
fn add_dir(h: &mut blake3::Hasher, root: &Path, skip: &[&str]) {
    let mut files = Vec::new();
    crate::files::walk_lenient(root, &mut files);
    files.retain(|f| {
        !f.strip_prefix(root)
            .ok()
            .and_then(|r| r.components().next())
            .and_then(|c| c.as_os_str().to_str())
            .is_some_and(|c| skip.contains(&c))
    });
    files.sort();
    for f in files {
        if let Ok(rel) = f.strip_prefix(root) {
            h.update(rel.to_string_lossy().as_bytes());
            h.update(&std::fs::read(&f).unwrap_or_default());
        }
    }
}

/// A build running, and the last one's end.
#[derive(Default)]
struct Build {
    started: Option<std::time::Instant>,
    error: Option<String>,
    seconds: Option<f64>,
}

static BUILD: Mutex<Option<Build>> = Mutex::new(None);

/// Whether a preview build is running.
pub(crate) fn building() -> bool {
    BUILD
        .lock()
        .expect("build")
        .as_ref()
        .is_some_and(|b| b.started.is_some())
}

/// Whether the game has a model to play: its package holds a model.toml,
/// on either platform (an arcade game's model plays too, issue #3).
fn has_model(rb: &Rebuild) -> bool {
    gp_model::parts::exists(&rb.game)
}

pub(crate) fn status(paths: &Paths, repo: &Path, game: &str, rb: &Rebuild) -> Value {
    let cur = current(paths, game);
    let is_built = built(&cur);
    let made = std::fs::read_to_string(cur.join(".key")).unwrap_or_default();
    let b = BUILD.lock().expect("build");
    let b = b.as_ref();
    json!({
        "model": has_model(rb),
        // Still what gp game new --empty wrote: nothing of the game is
        // made yet, and the page says so where it would play.
        "starter": crate::game_empty::untouched(&rb.game),
        "built": is_built,
        // Older than the model: still played, while a newer one builds.
        "stale": is_built && made.trim() != content_key(paths, &source(repo), rb),
        // Which build is played: a page holding another reloads.
        "build": is_built.then(|| made.trim().to_owned()),
        "building": b.and_then(|b| b.started).map(|t| t.elapsed().as_secs_f64()),
        "error": b.and_then(|b| b.error.clone()),
        "seconds": b.and_then(|b| b.seconds),
    })
}

/// Builds the preview again when the one played is older than the model
/// or the preview's code, so the next PLAY THE REBUILD or FREE PLAY plays
/// the model as it stands rather than the build before the change. Only a
/// preview built once is kept up to date: the first build waits until the
/// page asks for it. The server calls this every half minute.
pub(crate) fn refresh(paths: &Paths, repo: &Path, game: &str, rb: &Rebuild, rom: &[u8]) {
    let cur = current(paths, game);
    if building() || !built(&cur) {
        return;
    }
    let made = std::fs::read_to_string(cur.join(".key")).unwrap_or_default();
    if made.trim() != content_key(paths, &source(repo), rb)
        && let Err(e) = build(paths, repo, game, rb, rom)
    {
        eprintln!("gp mechanic: couldn't build the rebuild's preview again: {e:#}");
    }
}

/// Starts building the preview into the spare slot, unless a build is
/// running; the slot becomes current when the build succeeds.
pub(crate) fn build(
    paths: &Paths,
    repo: &Path,
    game: &str,
    rb: &Rebuild,
    rom: &[u8],
) -> Result<()> {
    let mut b = BUILD.lock().expect("build");
    let state = b.get_or_insert_with(Build::default);
    if state.started.is_some() {
        return Ok(());
    }
    if !has_model(rb) {
        bail!(
            "{game} has no model to play: {} has no model.toml",
            rb.game.display()
        );
    }
    let assets = rb.assets_for(paths, rom)?;
    let (dir, slot) = spare(paths, game);
    let pointer = out_dir(paths, game).join("current");
    state.started = Some(std::time::Instant::now());
    state.error = None;
    let repo = source(repo);
    let (model, module, key) = (
        rb.game.clone(),
        rb.module_now(),
        content_key(paths, &repo, rb),
    );
    std::thread::spawn(move || {
        let t = std::time::Instant::now();
        let r = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                std::process::Command::new("bash")
                    .arg(repo.join("scripts/web/build-preview.sh"))
                    .arg(&dir)
                    .arg(&model)
                    .arg(&assets)
                    .current_dir(&repo)
                    .output()
                    .map_err(|e| e.to_string())
            })
            .and_then(|o| {
                if o.status.success() {
                    // The game's module beside the build, or none: a slot
                    // built before for a module that has gone keeps no
                    // stale one.
                    let m = dir.join("module.wasm");
                    let moved = match &module {
                        Some(src) => std::fs::copy(src, &m).map(|_| ()),
                        None if m.exists() => std::fs::remove_file(&m),
                        None => Ok(()),
                    };
                    // The key first, then the switch: the page never plays
                    // a half-written slot.
                    moved
                        .and_then(|()| std::fs::write(dir.join(".key"), &key))
                        .and_then(|()| std::fs::write(&pointer, slot))
                        .map_err(|e| e.to_string())
                } else {
                    let err = String::from_utf8_lossy(&o.stderr);
                    let tail: Vec<&str> = err.lines().rev().take(6).collect();
                    Err(tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
                }
            });
        let mut b = BUILD.lock().expect("build");
        let state = b.get_or_insert_with(Build::default);
        state.started = None;
        state.seconds = Some(t.elapsed().as_secs_f64());
        state.error = r.err();
    });
    Ok(())
}

/// The switches and presets of the preview being played, for FREE PLAY's
/// settings: from the build's own profiles.toml (the one the preview
/// applies), else the game's, else none. Each group with its switches and
/// their descriptions and its values with their ranges, in the file's
/// order, and each preset with its switches and values; `base` is the model
/// as written.
pub(crate) fn profiles(paths: &Paths, game: &str, rb: &Rebuild) -> Result<Value> {
    let built = current(paths, game);
    let dir = if built.join(gp_model::profile::PROFILES_FILE).is_file() {
        built
    } else {
        rb.game.clone()
    };
    let p = gp_model::profile::Profiles::read_dir(&dir).map_err(anyhow::Error::msg)?;
    let groups: Vec<Value> = p
        .groups
        .iter()
        .map(|g| {
            json!({
                "name": g.name,
                "title": g.heading(),
                "description": g.description,
                "switches": g
                    .switches
                    .iter()
                    .map(|s| json!({"name": s.name, "description": s.description}))
                    .collect::<Vec<_>>(),
                "values": g.values,
            })
        })
        .collect();
    let presets: Vec<Value> = p
        .presets
        .iter()
        .map(|(name, pr)| {
            json!({
                "name": name,
                "description": pr.description,
                "switches": pr.switches,
                "values": pr.values,
            })
        })
        .collect();
    Ok(json!({
        "base": gp_model::profile::BASE,
        "groups": groups,
        "presets": presets,
    }))
}

/// The model's state at frame `frame` of the stored play `path` (the
/// original's state there, translated), for the page to load into the
/// preview: the original stands one frame before and takes that frame's
/// presses, so the start is the frame itself when the game reads the pad
/// on it. Until the game is in play (a title screen) the mapping's start
/// doesn't hold and this says so; the page tries again. Frame 0 is
/// power-on ([`at_power_on`]).
///
/// The model stands at the frame a lockstep from power-on would have it
/// at, one step for each frame the original read the pad (the start
/// cache's prefix): a model that counts its own frames (a boot that waits
/// so many frames from the model's first) then goes on with the original.
/// Until 2026-11-19 it stood at its first frame wherever it started, so
/// one started in the boot waited the whole boot again and trailed the
/// original on the screen page by as many frames as it joined late.
///
/// With `later` (a clip's start, mechanic/screen.js startModelAtClip) the
/// start is the first frame the model stands for at or after `frame`, as
/// far as the play goes, as gp clip score takes a clip's: a clip that
/// starts in the boot or on a title screen has the model join where the
/// game is in play (`original_frame` says where), and one that never
/// reaches play says `"started": false`. Until 2026-12-17 the play was cut
/// at `frame` for a clip too, and a clip from the boot showed the person an
/// error in place of the model
/// (trouble-the-page-showed-the-person-an-error-the-f8e37c).
pub(crate) fn start(
    paths: &Paths,
    rb: &Rebuild,
    rom: &[u8],
    path: &str,
    frame: u64,
    later: bool,
) -> Result<Value> {
    use gp_interp::lockstep::{Mode, Options};
    if !has_model(rb) {
        bail!("there is no model of this game to start");
    }
    let opened = opened(paths, rb, rom)?;
    let (source, mapping) = (&opened.0, &opened.1);
    if frame == 0 {
        return at_power_on(source, mapping);
    }
    let mut log = super::paths::read_path(&paths.home, path)?;
    let at = usize::try_from(frame)?;
    if at > log.frames.len() {
        bail!("the play has {} frames, not {frame}", log.frames.len());
    }
    if !later {
        log.frames.truncate(at);
    }
    let inputs = crate::run::frames(&log);
    let spec = source.spec.clone();
    let opts = Options {
        mode: Mode::Free,
        from: Some(frame),
        until_start: true,
        ..Options::default()
    };
    let (mut original, p) = prefix_at(paths, rom, source, mapping, &log, &inputs, &opts, at - 1)?;
    let mut model = source.open()?;
    let ls = gp_interp::lockstep::lockstep_resumed(
        &mut original,
        &mut model,
        &spec,
        mapping,
        &inputs,
        &opts,
        None,
        p,
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    if later && ls.start.is_none() {
        return Ok(json!({
            "started": false,
            "why": format!("the game isn't in play at or after frame {frame} of the play"),
        }));
    }
    let s = ls.start.ok_or_else(|| {
        anyhow::anyhow!(
            "the original never reached a frame the model stands for at frame {frame} (the mapping's start doesn't hold, or the frame was one the game didn't read the pad on)"
        )
    })?;
    Ok(json!({
        "original_frame": s.original_frame,
        "frame": s.frame,
        "state": base64::engine::general_purpose::STANDARD.encode(&s.state),
        "missing": s.notes.iter().filter(|n| n.how.name() == "missing").count(),
        "notes": s.notes.len(),
        "draw_sites": draw_sites(mapping),
    }))
}

/// [`start`] at frame 0, power-on: no frame of the original stands before
/// it, so the model stands there as it opens, as a lockstep from power-on
/// has it, and takes the clip's presses from its first frame. Until
/// 2026-11-23 frame 0 said "the game hasn't started", so LOOK AT IT on a
/// clip of the whole power-on showed no model.
fn at_power_on(source: &crate::hosted::Source, mapping: &Mapping) -> Result<Value> {
    let model = source.open()?;
    let state = gp_runtime::Runtime::canonical_state(&model);
    Ok(json!({
        "original_frame": 0,
        "frame": 0,
        "state": base64::engine::general_purpose::STANDARD.encode(state),
        "missing": 0,
        "notes": 0,
        "draw_sites": draw_sites(mapping),
    }))
}

/// The original after the first `k` frames of `log` and where a lockstep
/// from power-on stands there ([`gp_interp::lockstep::Prefix`]): from the
/// start cache, under the clip scorer's tag, else played once from
/// power-on and kept.
#[allow(clippy::too_many_arguments)]
fn prefix_at(
    paths: &Paths,
    rom: &[u8],
    source: &crate::hosted::Source,
    mapping: &Mapping,
    log: &gp_evidence::input_log::InputLog,
    inputs: &[gp_runtime::InputFrame],
    opts: &gp_interp::lockstep::Options,
    k: usize,
) -> Result<(
    crate::original::OriginalRuntime,
    gp_interp::lockstep::Prefix,
)> {
    use crate::clip::cache;
    use crate::original::OriginalRuntime;
    use gp_evidence::manifest::PowerOn;
    let home = &paths.home;
    let key = cache::start_key(rom, &PowerOn::default(), &log.frames, k);
    let tag = crate::clip_score::prefix_tag(mapping);
    if cache::starts_on()
        && let Some(p) = cache::read_note(home, &key, &tag)
            .and_then(|b| serde_json::from_slice::<gp_interp::lockstep::Prefix>(&b).ok())
            .filter(|p| p.inputs == k)
        && let Some(saved) = cache::read_start(home, &key, rom, PowerOn::default())
    {
        return Ok((OriginalRuntime::from_saved(rom, &saved)?, p));
    }
    let mut original = OriginalRuntime::of_rom(rom)?;
    let mut interp = source.open()?;
    let p = gp_interp::lockstep::prefix(
        &mut original,
        &mut interp,
        &source.spec,
        mapping,
        inputs,
        opts,
        k,
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    if cache::starts_on() {
        cache::write_start_of(home, &key, &original)?;
        cache::write_note(home, &key, &tag, &serde_json::to_vec(&p)?);
    }
    Ok((original, p))
}

/// The mapping's draw sites for the page's player to record the
/// original's random draws at, a site a line
/// ([`gp_arcade::draws::Site::line`]), when the mapping scores with them
/// (`score_draws`): the page hands each frame's draws to the model as a
/// clip's score does, so the two make the same random choices live.
/// Null when it doesn't.
pub(crate) fn draw_sites(mapping: &Mapping) -> Value {
    if !mapping.score_draws || mapping.draws.is_empty() {
        return Value::Null;
    }
    let lines: String = crate::lockstep::arcade_sites(mapping)
        .iter()
        .map(|s| s.line() + "\n")
        .collect();
    json!(lines)
}

/// [`draw_sites`] of the game's mapping as it is on disk, without opening
/// the model: null when there is none or it doesn't read.
pub(crate) fn draw_sites_of(rb: &Rebuild) -> Value {
    std::fs::read_to_string(rb.game.join(gp_interp::mapping::MAPPING_FILE))
        .ok()
        .and_then(|t| Mapping::parse(&t).ok())
        .map_or(Value::Null, |m| draw_sites(&m))
}

/// The model and its mapping, opened once and kept while their files and
/// the module are unchanged: each start of the rebuild needs them, and
/// opening them (the module above all) takes seconds. The last two are
/// kept, so the screen going between main's model and a gate card's
/// (BEFORE and AFTER, [`super::ask_look`]) opens neither again.
pub(crate) type Opened = std::sync::Arc<(crate::hosted::Source, Mapping)>;
static OPENED: Mutex<Vec<(blake3::Hash, Opened)>> = Mutex::new(Vec::new());
const OPENED_KEPT: usize = 2;

pub(crate) fn opened(paths: &Paths, rb: &Rebuild, rom: &[u8]) -> Result<Opened> {
    let mut h = blake3::Hasher::new();
    h.update(
        gp_model::parts::read_text(&rb.game)
            .unwrap_or_default()
            .as_bytes(),
    );
    h.update(&std::fs::read(rb.game.join(gp_interp::mapping::MAPPING_FILE)).unwrap_or_default());
    let module = rb.module_now();
    if let Some(m) = &module {
        h.update(&std::fs::read(m).unwrap_or_default());
    }
    if let Some((_, sha)) = &rb.rom {
        h.update(sha.as_bytes());
    }
    h.update(rb.game.as_os_str().as_encoded_bytes());
    let key = h.finalize();
    {
        let kept = OPENED.lock().expect("opened");
        if let Some((_, o)) = kept.iter().find(|(k, _)| *k == key) {
            return Ok(o.clone());
        }
    }
    let mfile = rb.game.join(gp_interp::mapping::MAPPING_FILE);
    let mapping = Mapping::parse(
        &std::fs::read_to_string(&mfile).with_context(|| format!("reading {}", mfile.display()))?,
    )
    .map_err(|e| anyhow::anyhow!("{}: {e}", mfile.display()))?;
    let assets = rb.assets_for(paths, rom)?;
    let (source, _) =
        crate::hosted::Source::open_dir(&rb.game, Some(&assets), paths, module.as_deref())?;
    let o: Opened = std::sync::Arc::new((source, mapping));
    let mut kept = OPENED.lock().expect("opened");
    kept.retain(|(k, _)| *k != key);
    kept.push((key, o.clone()));
    if kept.len() > OPENED_KEPT {
        kept.remove(0);
    }
    Ok(o)
}

/// A file of the preview: the page's scripts from the repo (so a build
/// made before a fix still runs it), the rest from the build.
/// The themes the screen offers for `game`, each by the id the page picks
/// it by with the folder its look.txt is in, found again on every request
/// so a theme's edit shows on the next load ([`themes_of`] with the game's
/// folder).
pub(crate) fn own_themes(paths: &Paths, game: &str) -> Vec<(String, PathBuf)> {
    themes_of(paths, game, game_folder(paths, game).as_deref())
}

/// The game's folder, `GAME` in the games checkout, in gameprinter's own
/// templates/ or among the person's copies (GitHub issue 409), looked up
/// without reading any template (the screen asks every second).
fn game_folder(paths: &Paths, game: &str) -> Option<PathBuf> {
    if !super::name_ok(game) {
        return None;
    }
    [
        crate::theme_template::games_root(),
        Some(crate::serve::repo_root().join("templates")),
        Some(paths.home.join("work").join("mcp")),
    ]
    .into_iter()
    .flatten()
    .map(|r| r.join(game))
    .find(|d| d.join("template.toml").is_file() || d.join("roms.toml").is_file())
}

/// The themes of [`own_themes`], the first of an id kept: each folder a
/// row of the quest log names for its clip's look (`gp mechanic queue
/// --look DIR`, kept as the clip's `look_dir`), the person's theme copies
/// made from `game`, then the game folder's own themes, published or not
/// (`GAME/themes/NAME`, the kit left out), with no server of its own
/// (docs/mechanic-page.md, the screen).
pub(crate) fn themes_of(
    paths: &Paths,
    game: &str,
    folder: Option<&Path>,
) -> Vec<(String, PathBuf)> {
    use crate::journeys::{Kind, list, look_dir};
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut add = |id: &str, dir: Option<PathBuf>| {
        if let Some(d) = dir
            && super::name_ok(id)
            && id != "game"
            && !out.iter().any(|(i, _)| i == id)
        {
            out.push((id.to_owned(), d));
        }
    };
    if let Ok(f) = super::session::queue_file(paths, game) {
        for r in super::session::read_queue(&f) {
            let c = &r["clip"];
            if let (Some(id), Some(d)) = (c["look"].as_str(), c["look_dir"].as_str()) {
                add(id, look_dir(Path::new(d)));
            }
        }
    }
    for c in list(&paths.home, None) {
        if c.kind == Kind::Theme && c.from.as_ref().is_some_and(|o| o.name == game) {
            add(&c.name, look_dir(&c.dir));
        }
    }
    if let Some(g) = folder {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(g.join("themes"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && !p.ends_with("kit"))
            .collect();
        dirs.sort();
        for d in dirs {
            let id = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
            add(id, look_dir(&d));
        }
    }
    out
}

/// Each of the person's themes for `game` with a stamp of what the screen
/// draws from it: a theme being made changes the screen by itself, once
/// the page sees the stamp change and settle (mechanic/theme-change.js).
///
/// The stamp is of content, not of times: the names and bytes of the
/// theme's files, left out the ones no screen draws ([`drawn`]). It was
/// the newest write time of any file under the folder, so a run's ledger
/// line, a record, a lock, or the same pictures staged again with new
/// times each started the model on the screen again (GitHub issue 90).
pub(crate) fn theme_times(paths: &Paths, game: &str) -> Vec<(String, u64)> {
    own_themes(paths, game)
        .into_iter()
        .map(|(id, dir)| (id, stamp(&dir)))
        .collect()
}

/// Whether the screen draws from a theme's file `rel` (its path under the
/// theme's folder): not a file whose name starts with a dot, the record of
/// what a picture was made from, the frame checks' report, a lock, a
/// ledger, a pose's or a sheet's record, or a text log.
fn drawn(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if rel
        .components()
        .any(|c| c.as_os_str().to_str().is_some_and(|p| p.starts_with('.')))
    {
        return false;
    }
    if matches!(name, "made-from.txt" | "frame-checks.txt") {
        return false;
    }
    !matches!(
        rel.extension().and_then(|e| e.to_str()),
        Some("jsonl" | "json" | "lock" | "log" | "toml" | "tmp")
    )
}

/// A file's content hash, kept by its path, length and write time so a
/// poll reads only the files that changed.
static HASHES: std::sync::Mutex<std::collections::BTreeMap<PathBuf, Hashed>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// A file's length and write time when it was read, and its content hash.
type Hashed = (u64, std::time::SystemTime, [u8; 32]);

fn content_hash(f: &Path) -> Option<[u8; 32]> {
    let m = std::fs::metadata(f).ok()?;
    let key = (m.len(), m.modified().ok()?);
    if let Ok(h) = HASHES.lock()
        && let Some((len, at, hash)) = h.get(f)
        && (*len, *at) == key
    {
        return Some(*hash);
    }
    let hash = *blake3::hash(&std::fs::read(f).ok()?).as_bytes();
    if let Ok(mut h) = HASHES.lock() {
        h.insert(f.to_owned(), (key.0, key.1, hash));
    }
    Some(hash)
}

/// A stamp of what the screen draws from the theme folder `dir`: a hash of
/// each drawn file's path and content, in path order, cut to 53 bits so it
/// is a whole number in JSON. 0 when nothing can be read.
fn stamp(dir: &Path) -> u64 {
    let mut files = Vec::new();
    crate::files::walk_lenient(dir, &mut files);
    let mut rels: Vec<(PathBuf, PathBuf)> = files
        .into_iter()
        .filter_map(|f| Some((f.strip_prefix(dir).ok()?.to_owned(), f)))
        .filter(|(rel, f)| f.is_file() && drawn(rel))
        .collect();
    rels.sort();
    if rels.is_empty() {
        return 0;
    }
    let mut h = blake3::Hasher::new();
    for (rel, f) in &rels {
        h.update(rel.to_string_lossy().as_bytes());
        h.update(&[0]);
        h.update(&content_hash(f).unwrap_or([0; 32]));
    }
    let b = h.finalize();
    let mut eight = [0u8; 8];
    eight.copy_from_slice(&b.as_bytes()[..8]);
    u64::from_le_bytes(eight) >> 11
}

pub(crate) fn file(paths: &Paths, repo: &Path, game: &str, name: &str) -> Result<Response> {
    let own = own_themes(paths, game);
    file_in(repo, &current(paths, game), &own, name)
}

/// A file of the preview built into `built` ([`file`] for main's, a gate
/// card's look for one built from its patch, [`super::ask_look`]), its
/// looks drawn from the theme folders `own` (by id).
pub(crate) fn file_in(
    repo: &Path,
    built: &Path,
    own: &[(String, PathBuf)],
    name: &str,
) -> Result<Response> {
    if name.is_empty()
        || name.contains("..")
        || name.starts_with('/')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
    {
        return Ok(Response::error(404, "not found"));
    }
    // The person's own themes for this game (their theme copies, made
    // from it), offered as the preview's looks: the side by side shows the
    // rebuilt game in a theme being made beside the original.
    if name == "preview.json" && !own.is_empty() {
        let Ok(b) = std::fs::read(built.join(name)) else {
            return Ok(Response::error(404, "not in the preview: build it first"));
        };
        let mut v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        v["looks"] = json!(true);
        return Ok(Response::game_file(
            "application/json",
            serde_json::to_vec(&v).unwrap_or_default(),
        ));
    }
    // Each theme with its stamp, its newest file's time (as /api/screen
    // gives it): the page asks for a theme's files with `?v=STAMP`, so a
    // picture written again under the same name is a new address and is
    // drawn new on the next load, whatever the browser kept
    // (theme-files-never-stale).
    if name == "themes/index.json" {
        let list: Vec<Value> = own
            .iter()
            .map(|(id, dir)| json!({ "id": id, "stamp": stamp(dir) }))
            .collect();
        return Ok(Response::game_file(
            "application/json",
            serde_json::to_vec(&json!({ "themes": list })).unwrap_or_default(),
        ));
    }
    if let Some(rest) = name.strip_prefix("themes/")
        && let Some((id, file)) = rest.split_once('/')
        && let Some((_, dir)) = own.iter().find(|(i, _)| i == id)
    {
        let f = dir.join(file);
        let kind = match f.extension().and_then(|x| x.to_str()) {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("wav") => "audio/wav",
            _ => "text/plain; charset=utf-8",
        };
        return Ok(match std::fs::read(&f) {
            Ok(b) => Response::game_file(kind, b),
            Err(_) => Response::error(404, "not in the theme"),
        });
    }
    let page = source(repo).join("scripts/web/page");
    let f = if page.join(name).is_file() && page_scripts(&page).contains(name) {
        page.join(name)
    } else {
        built.join(name)
    };
    let kind = match f.extension().and_then(|x| x.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "text/plain; charset=utf-8",
    };
    match std::fs::read(&f) {
        Ok(b) => Ok(Response::game_file(kind, b)),
        Err(_) if imports_of(&page, "preview.js").contains(name) => Ok(Response::error(
            404,
            &format!(
                "{name}: the checkout's preview.js imports it, and neither {} nor the preview build has it, so the page can't start",
                page.display()
            ),
        )),
        Err(_) => Ok(Response::error(404, "not in the preview: build it first")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's own files are those the checkout's scripts.txt names and
    /// every script its preview.js imports, read when each is asked for: a
    /// script new in the checkout is served from it beside the preview.js
    /// that imports it, not from an older build (2026-12-08: theme-files.js,
    /// "does not provide an export named 'readPieces'"). Any other file is
    /// the build's. A script preview.js imports that neither has is said
    /// in the answer and by gp loop health.
    #[test]
    fn the_pages_scripts_are_the_checkouts_list_and_what_preview_js_imports() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        let page = repo.join("scripts/web/page");
        let home = d.path().join("home");
        let built = home.join("work/mechanic-preview/g/a");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::create_dir_all(&built).unwrap();
        let put =
            |dir: &Path, name: &str, body: &str| std::fs::write(dir.join(name), body).unwrap();
        put(&page, PAGE_LIST, "# the page\nindex.html\npreview.js\n");
        put(&page, "index.html", "tree page");
        put(
            &page,
            "preview.js",
            "import { a } from \"./a.js\";\nimport { readPieces } from './theme-files.js';\nimport \"./late.js\";\n// The public page's, never asked for here: no problem when missing.\nconst m = await import(\"./lift.js\");\n",
        );
        put(&page, "a.js", "import { b } from \"./b.js\";\n");
        put(&page, "b.js", "tree b");
        put(&page, "theme-files.js", "tree theme files");
        put(&page, "late.js", "tree late");
        for (n, b) in [
            ("index.html", "old page"),
            ("theme-files.js", "old theme files"),
            ("b.js", "old b"),
            ("bundle.json", "{}"),
            ("gp_web.wasm", "wasm"),
        ] {
            put(&built, n, b);
        }
        let got = |name: &str| {
            let r = file_in(&repo, &built, &[], name).unwrap();
            (r.status, String::from_utf8(r.body).unwrap())
        };
        assert_eq!(got("index.html"), (200, "tree page".into()));
        assert_eq!(got("theme-files.js"), (200, "tree theme files".into()));
        assert_eq!(got("b.js"), (200, "tree b".into()), "imported through a.js");
        assert_eq!(got("late.js"), (200, "tree late".into()));
        assert_eq!(got("bundle.json"), (200, "{}".into()));
        let paths = crate::test_paths(&home);
        assert!(page_problems(&paths, &repo).is_empty());
        assert!(
            missing_scripts(&page, &built).is_empty(),
            "lift.js is loaded only where wanted"
        );
        // A script the checkout's preview.js imports that neither has.
        std::fs::remove_file(page.join("late.js")).unwrap();
        assert_eq!(missing_scripts(&page, &built), ["late.js"]);
        let (status, body) = got("late.js");
        assert_eq!(status, 404);
        assert!(
            body.contains("late.js: the checkout's preview.js imports it"),
            "{body}"
        );
        let said = page_problems(&paths, &repo);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("g's game page can't start") && said[0].contains("imports late.js"),
            "{said:?}"
        );
        // The build's own copy is served when the checkout has none.
        put(&built, "late.js", "old late");
        assert_eq!(got("late.js"), (200, "old late".into()));
        assert!(page_problems(&paths, &repo).is_empty());
        let (status, body) = got("nothing.js");
        assert_eq!(status, 404);
        assert!(body.contains("build it first"), "{body}");
    }

    /// GitHub issue 90: a theme's stamp is of what the screen draws. A
    /// run's ledger line, a pose's record, a making marker, a lock, the
    /// made-from record and the same picture written again with a new time
    /// leave it as it was; a changed picture or art.txt moves it.
    #[test]
    fn a_themes_stamp_moves_only_with_what_the_screen_draws() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("theme");
        std::fs::create_dir_all(t.join("art")).unwrap();
        std::fs::create_dir_all(t.join("poses")).unwrap();
        std::fs::write(t.join("art.txt"), "pic a art/a.png\n").unwrap();
        std::fs::write(t.join("art/a.png"), b"picture one").unwrap();
        let first = stamp(&t);
        assert_ne!(first, 0);
        assert!(first < (1u64 << 53), "a whole number in JSON");
        for (f, body) in [
            ("ledger.jsonl", "{\"event\":\"submitted\"}\n"),
            ("poses/P1.making.json", "{\"state\":\"making\"}"),
            ("poses/P1.toml", "cell = \"P1\"\n"),
            ("poses/P1.candidates.jsonl", "{}\n"),
            ("run.lock", "1"),
            ("made-from.txt", "a.png from P1\n"),
            ("frame-checks.txt", "ok\n"),
            (".staged.json", "{}"),
        ] {
            std::fs::write(t.join(f), body).unwrap();
            assert_eq!(stamp(&t), first, "{f} is not drawn");
        }
        // The same picture written again, with a later time.
        std::fs::write(t.join("art/a.png"), b"picture one").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(t.join("art/a.png"))
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(stamp(&t), first, "the same bytes are the same theme");
        // A new picture, and a changed art.txt, each move it.
        std::fs::write(t.join("art/a.png"), b"picture two").unwrap();
        let second = stamp(&t);
        assert_ne!(second, first);
        std::fs::write(t.join("art.txt"), "pic a art/a.png\npic b art/a.png\n").unwrap();
        assert_ne!(stamp(&t), second);
        assert!(drawn(Path::new("art/a.png")) && drawn(Path::new("look.txt")));
        assert!(!drawn(Path::new("poses/P1.toml")) && !drawn(Path::new(".staged.json")));
    }

    use crate::test_paths as paths;

    #[test]
    fn the_slots_take_turns_and_only_a_built_one_is_current() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        assert!(current(&p, "mosshop").ends_with("a"));
        assert_eq!(spare(&p, "mosshop").1, "a");
        let a = out_dir(&p, "mosshop").join("a");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("gp_web.wasm"), b"").unwrap();
        std::fs::write(a.join("bundle.json"), b"{}").unwrap();
        std::fs::write(out_dir(&p, "mosshop").join("current"), "a").unwrap();
        assert_eq!(spare(&p, "mosshop").1, "b");
        std::fs::write(out_dir(&p, "mosshop").join("current"), "b").unwrap();
        assert!(current(&p, "mosshop").ends_with("b"));
    }

    /// Run where gp was built in a worktree of the person's checkout (one
    /// holding another commit than the person's branch),
    /// the preview is the person's checkout's: its key is that checkout's
    /// crates, and its page scripts are that checkout's (row
    /// screen-page-banked-pictures).
    #[test]
    fn the_preview_is_built_from_the_persons_checkout_not_a_build_tree() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let git = |dir: &Path, args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        let write = |root: &Path, rel: &str, text: &str| {
            let f = root.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        // The person's checkout, on their branch.
        let own = d.path().join("own");
        std::fs::create_dir_all(&own).unwrap();
        git(&own, &["init", "-q", "-b", "main"]);
        write(
            &own,
            "crates/gp-look/src/board.rs",
            "// the branch's board\n",
        );
        write(
            &own,
            "scripts/web/page/preview.js",
            "// the branch's page\n",
        );
        write(
            &own,
            "scripts/web/page/scripts.txt",
            "index.html\npreview.js\n",
        );
        git(&own, &["add", "-A"]);
        git(&own, &["commit", "-qm", "first"]);
        // The build tree, a worktree of it holding other code.
        let tree = d.path().join("tree");
        git(
            &own,
            &["worktree", "add", "-q", "--detach", &tree.to_string_lossy()],
        );
        write(
            &tree,
            "crates/gp-look/src/board.rs",
            "// a gate try's board\n",
        );
        write(
            &tree,
            "scripts/web/page/preview.js",
            "// a gate try's page\n",
        );

        let game = d.path().join("games/rooftop");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("model.toml"), "").unwrap();
        let assets = d.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let rb = Rebuild {
            game,
            module: None,
            follows: false,
            rom: None,
            assets: Some(assets),
        };
        // A slot built from the person's checkout as it stands.
        let a = out_dir(&p, "rooftop").join("a");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("gp_web.wasm"), b"").unwrap();
        std::fs::write(a.join("bundle.json"), b"{}").unwrap();
        std::fs::write(a.join(".key"), content_key(&p, &own, &rb)).unwrap();
        std::fs::write(out_dir(&p, "rooftop").join("current"), "a").unwrap();
        assert_ne!(content_key(&p, &own, &rb), content_key(&p, &tree, &rb));

        let st = status(&p, &tree, "rooftop", &rb);
        assert_eq!(st["built"], json!(true));
        assert_eq!(
            st["stale"],
            json!(false),
            "the build tree's crates aren't the preview's"
        );
        assert_eq!(
            file(&p, &tree, "rooftop", "preview.js").unwrap().body,
            b"// the branch's page\n"
        );
        // A change on the person's branch makes it stale.
        write(
            &own,
            "crates/gp-look/src/board.rs",
            "// the branch's board, changed\n",
        );
        assert_eq!(status(&p, &tree, "rooftop", &rb)["stale"], json!(true));
    }

    /// The screen offers the game folder's own themes (the kit and a folder
    /// with no look left out) and the folder a row names for its look,
    /// which wins over a theme of the same id; each is read from disk as it
    /// is, so an edit shows on the next load.
    #[test]
    fn the_screen_offers_the_games_themes_and_a_rows_theme_folder() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let look = |dir: &Path, id: &str| {
            std::fs::create_dir_all(dir.join("theme")).unwrap();
            std::fs::write(dir.join("theme/look.txt"), format!("gp-look 1\nid {id}\n")).unwrap();
        };
        let game = d.path().join("games/rooftop");
        look(&game.join("themes/dusk"), "dusk");
        look(&game.join("themes/kit"), "kit");
        std::fs::create_dir_all(game.join("themes/half-made")).unwrap();
        let ids = |v: &[(String, PathBuf)]| v.iter().map(|(i, _)| i.clone()).collect::<Vec<_>>();
        let found = themes_of(&p, "rooftop", Some(&game));
        assert_eq!(ids(&found), ["dusk"]);
        assert_eq!(found[0].1, game.join("themes/dusk/theme"));

        let work = d.path().join("work/dusk");
        look(&work, "dusk");
        let other = d.path().join("elsewhere/neon");
        look(&other, "neon");
        let q = super::super::session::queue_file(&p, "rooftop").unwrap();
        std::fs::create_dir_all(q.parent().unwrap()).unwrap();
        std::fs::write(
            &q,
            serde_json::to_vec(&json!([
                {"mechanic": "a", "clip": {"n": 1, "look": "dusk", "look_dir": work}},
                {"mechanic": "b", "clip": {"n": 2, "look": "neon", "look_dir": other}},
                {"mechanic": "c", "clip": {"n": 3, "look": "game"}},
            ]))
            .unwrap(),
        )
        .unwrap();
        let found = themes_of(&p, "rooftop", Some(&game));
        assert_eq!(ids(&found), ["dusk", "neon"]);
        assert_eq!(found[0].1, work.join("theme"));
        assert_eq!(found[1].1, other.join("theme"));
    }

    /// A theme's picture written again under the same name
    /// (theme-files-never-stale): themes/index.json gives the theme a new
    /// stamp, the page's `?v=STAMP` on the file is a new address, and the
    /// file at it is the new picture, never one a browser kept.
    #[test]
    fn a_theme_file_written_again_under_its_name_gets_a_new_stamp() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let repo = d.path().join("repo");
        let night = d.path().join("elsewhere/night");
        std::fs::create_dir_all(night.join("theme")).unwrap();
        std::fs::write(night.join("theme/look.txt"), "gp-look 1\nid night\n").unwrap();
        let pic = night.join("theme/sprite-hero_part-02.png");
        let at = |secs: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        // The picture written at `secs`, the rest of the theme long before.
        let write = |bytes: &[u8], secs: u64| {
            std::fs::write(&pic, bytes).unwrap();
            for (f, t) in [
                (night.join("theme/look.txt"), 1_000),
                (night.join("theme"), 1_000),
                (pic.clone(), secs),
            ] {
                std::fs::File::open(&f)
                    .unwrap()
                    .set_modified(at(t))
                    .unwrap();
            }
        };
        let q = super::super::session::queue_file(&p, "rooftop").unwrap();
        std::fs::create_dir_all(q.parent().unwrap()).unwrap();
        std::fs::write(
            &q,
            serde_json::to_vec(&json!([
                {"mechanic": "a", "clip": {"n": 1, "look": "night", "look_dir": night}},
            ]))
            .unwrap(),
        )
        .unwrap();
        let stamp = || {
            let r = file(&p, &repo, "rooftop", "themes/index.json").unwrap();
            let v: Value = serde_json::from_slice(&r.body).unwrap();
            assert_eq!(v["themes"][0]["id"], "night", "{v}");
            v["themes"][0]["stamp"].as_u64().unwrap()
        };
        // The stamp is of the theme's content (GitHub issue 90), so the
        // new picture moves it and the old one written again does not.
        write(b"old picture", 2_000);
        let before = stamp();
        write(b"old picture", 2_500);
        assert_eq!(stamp(), before, "the same picture, a later time");
        write(b"new picture", 3_000);
        let after = stamp();
        assert_ne!(
            before, after,
            "the same stamp: the page would ask the old address"
        );
        // The page's address for the file, its stamp a query, is the file
        // as it is now (the server reads the path alone).
        let got = file(&p, &repo, "rooftop", "themes/night/sprite-hero_part-02.png").unwrap();
        assert_eq!(got.status, 200);
        assert_eq!(got.body, b"new picture");
        // And the page asks for it with that stamp, so no copy kept under
        // the old address is drawn.
        let js = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/preview.js"),
        )
        .unwrap();
        assert!(
            js.contains("look.src = (f) => `themes/${id}/${f}${v}`;"),
            "preview.js asks for a theme's files without their stamp"
        );
    }

    #[test]
    fn a_file_is_one_of_the_builds_or_the_pages_scripts() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let repo = d.path().join("repo");
        std::fs::create_dir_all(repo.join("scripts/web/page")).unwrap();
        std::fs::write(repo.join("scripts/web/page/preview.js"), "js").unwrap();
        std::fs::write(
            repo.join("scripts/web/page").join(PAGE_LIST),
            "preview.js\n",
        )
        .unwrap();
        let a = out_dir(&p, "mosshop").join("a");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("bundle.json"), "{}").unwrap();
        assert_eq!(
            file(&p, &repo, "mosshop", "preview.js").unwrap().body,
            b"js"
        );
        assert_eq!(
            file(&p, &repo, "mosshop", "bundle.json").unwrap().body,
            b"{}"
        );
        for bad in ["../x", "/etc/passwd", "a b", ""] {
            assert_eq!(
                file(&p, &repo, "mosshop", bad).unwrap().status,
                404,
                "{bad}"
            );
        }
        assert_eq!(
            file(&p, &repo, "mosshop", "module.wasm").unwrap().status,
            404
        );
    }

    /// A clip that starts at power-on (frame 0) starts the model as it
    /// opens, with no original frame before it, and the state loads back
    /// into a new run of the model as the one it opens at.
    #[test]
    fn a_clip_from_power_on_starts_the_model_as_it_opens() {
        use base64::Engine as _;
        use gp_runtime::Runtime as _;
        let text = "[model]\nschema = \"0.4\"\nname = \"cab\"\ntitle = \"Cab\"\n\
                    description = \"A made-up game\"\nview = \"side\"\nframe_rate = \"30\"\n\
                    systems = [\"rules\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"exits\", \"camera\"]\n\
                    start_level = \"main\"\n\n[model.extensions]\nplatformer = \"0.4\"\n\n\
                    [entities.player]\nrole = \"player\"\nsize = [16, 16]\n\
                    hitbox = { x = 0, y = 0, w = 16, h = 16 }\n\n\
                    [levels.main]\nempty = true\nsize = [32, 30]\ntile_size = 16\n";
        let m = gp_model::Model::parse(text).unwrap();
        let mut lifted = gp_interp::Lifted::default();
        lifted.files.insert(
            "assets.toml".into(),
            "schema = 1\nplatform = \"arcade\"\nsource = \"cab\"\nsets = [\"cab\"]\n\n\
             [[asset]]\nname = \"tiles\"\nformat = \"mcr-tiles\"\nregion = \"gfx1\"\ncount = 1\nper_row = 1\n"
                .into(),
        );
        let bundle = gp_interp::Bundle::new(&m, lifted);
        let source = crate::hosted::Source::new(bundle, None).unwrap();
        let mapping = Mapping::parse(&format!(
            "schema = {}\nmodel = \"cab\"\nsource = \"cab\"\nalign = \"polled\"\n\
             [[field]]\npath = \"entities.player[0].x\"\nram = [0x40]\n",
            gp_interp::mapping::SCHEMA
        ))
        .unwrap();
        let r = at_power_on(&source, &mapping).unwrap();
        assert_eq!(r["original_frame"], json!(0));
        assert_eq!(r["frame"], json!(0));
        assert_eq!(r["missing"], json!(0));
        assert_eq!(r["draw_sites"], Value::Null);
        let state = base64::engine::general_purpose::STANDARD
            .decode(r["state"].as_str().unwrap())
            .unwrap();
        let opened = source.open().unwrap();
        assert_eq!(state, opened.canonical_state());
        let mut again = source.open().unwrap();
        again.load_state(&state).unwrap();
        assert_eq!(again.state_hash(), opened.state_hash());
    }
}
