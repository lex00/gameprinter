//! `gp mechanic start`: the page's server, on 127.0.0.1 only. It serves the
//! page (`mechanic/` in the repo), the player module (`gp_play.wasm`, built
//! by scripts/web/build-play.sh into target/play-web, or `$GP_PLAY_WASM`)
//! and the ROM the game's roms.toml names, found by hash in $GP_ROM_DIR.
//! For an arcade game (its package's platform), the player is
//! gp_arcade_play.wasm (`scripts/web/build-play.sh --arcade`, or
//! `$GP_ARCADE_PLAY_WASM`), served under the same name, and the ROM is the
//! romset's zip; its clips' logs are arcade input logs.
//! Every write comes from the page itself: a POST from another origin is
//! refused.
//!
//! | Route | What |
//! |---|---|
//! | `GET /` (and `/index.html`, the older page's address), `/screen.js`, `/screen.css`, `/ui.css`, `/nesplayer.js` | The page |
//! | `GET /gp_play.wasm`, `/rom` | The player and the ROM |
//! | `GET /gp_controls.wasm`, `/controls.js`, `/shell-keys.js`, `/scene-play.js` | The controls the page and the screen page read their keys and gamepads through (docs/controls.md): the module beside the player, or `$GP_CONTROLS_WASM`, and the public page's scripts; and the scenes of a theme (scene-play.js) |
//! | `GET /api/session` | The open session's state ([`Session::state`]) |
//! | `GET /api/working` | The mechanic the agent works on and its newest clip, for the idle screen |
//! | `GET /api/clips/N.log` | A clip as its full log from power-on |
//! | `GET /api/clips/N.draws` | The original's random draws over a clip as the page saw them while recording it (`POST /api/clips`'s `draws`, kept as `clips/NNN.draws`); 404 when none were kept |
//! | `GET /api/live` | The agent's model playing live: always empty here |
//! | `POST /api/paths` | Keeps the play so far as a path |
//! | `POST /api/clips` | Saves a clip: a path, a start and its own inputs, or a full log and a start; with a path, `draws` (a draws script) keeps the original's random draws the page saw over it beside it |
//! | `POST /api/talk` | The person's turn |
//! | `POST /api/pick` | Opens another mechanic of the quest log; nothing goes to the agent |
//! | `POST /api/handoff` | Hands a quest log row to the agent: its "Let's do" turn |
//! | `GET /api/clips/N/review.json`, `/api/clips/N/review/NAME.png` | A clip on the model beside the original ([`super::review`]) |
//! | `GET /api/clips/N.rebuild.json` | The same review as REVIEW REBUILD reads it: the pictures' addresses with the entities, what differs and the draws |
//! | `GET /api/screen/sprite-runs?id=CLIP` | A corpus clip's sprite runs for the screen page ([`super::sprite_runs`]): `scanning` while the scan runs off the page's thread, then its runs, kept by the clip and the model's version |
//! | `GET /api/clips/N.measure.json` | A clip's measurements, when `gp mechanic contacts` wrote them |
//! | `POST /api/clips/stage` | Whether a clip about to be handed off spans a stage |
//! | `GET /api/sealed`, `/api/sealed/ID.log` | The sealed runs, for the person alone; nothing is written |
//! | `GET /api/rebuild/scores` | The scoring status, `$GP_HOME/work/refine/GAME/status.json`, sealed rows left out |
//! | `GET /api/rebuild/status`, `/api/rebuild/profiles`, `POST /api/rebuild/build`, `/api/rebuild/start`, `GET /rebuild/*` | The rebuild played live ([`super::live`]) |
//! | `GET /api/rebuild/status?ask=ID`, `POST /api/rebuild/build` and `/api/rebuild/start` with `ask`, `GET /rebuild-ask/ID/*` | A gate card's look: the model as the card's patch would leave it ([`super::ask_look`]) |

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::http::{self, Request, Response};
use super::paths as clip_paths;
use super::session::{Session, current, queue_file, read_queue, set_current, update_queue};
use crate::Outcome;
use crate::original::Platform;

/// What `gp mechanic start` was asked.
#[derive(Clone, Copy)]
pub(crate) struct Start<'a> {
    pub game: &'a str,
    pub mechanic: Option<&'a str>,
    pub prompt: Option<&'a str>,
    pub port: u16,
    pub games: Option<&'a Path>,
    /// The game's built module, for the review of clips on the model.
    pub module: Option<&'a Path>,
    /// Whether to restart into a newly published `$GP_HOME/bin/gp`.
    pub follow: bool,
}

/// The largest request body: a play from power-on, about 11 bytes a frame,
/// for hours.
const MAX_BODY: usize = 16 << 20;

/// The repo holding the page (`mechanic/screen.html`): the working folder or
/// one above it, else the checkout gp was built from.
pub(crate) fn repo_root() -> Result<PathBuf> {
    crate::repo::find_repo(|d| d.join("mechanic/screen.html").is_file()).ok_or_else(|| {
        anyhow!("no mechanic/ page found: run gp mechanic start inside the gameprinter repo")
    })
}

/// The player module: `$GP_PLAY_WASM`, else gp_play.wasm published beside
/// this gp or the repo's target/play-web/gp_play.wasm
/// (crate::repo::player_file); for an arcade game, `$GP_ARCADE_PLAY_WASM`,
/// else gp_arcade_play.wasm the same way.
fn wasm_path(repo: &Path, platform: Platform) -> PathBuf {
    let (var, file) = match platform {
        Platform::Nes => ("GP_PLAY_WASM", "gp_play.wasm"),
        Platform::Arcade => ("GP_ARCADE_PLAY_WASM", "gp_arcade_play.wasm"),
    };
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map_or_else(|| crate::repo::player_file(repo, file), PathBuf::from)
}

/// The controls module the page and the screen page read their keys and gamepads
/// through (crates/gp-controls): `$GP_CONTROLS_WASM`, else gp_controls.wasm
/// beside the player, where scripts/web/build-play.sh builds it.
fn controls_wasm_path(player: &Path) -> PathBuf {
    std::env::var_os("GP_CONTROLS_WASM")
        .filter(|v| !v.is_empty())
        .map_or_else(|| player.with_file_name("gp_controls.wasm"), PathBuf::from)
}

/// A game's ROM sets: its roms.toml's sources, the package's scored set
/// (package.toml's `role = "scored"`, the one the clips are of) first, then
/// the rest in roms.toml's order; and the file.
fn sets_of(
    games: Option<&Path>,
    game: &str,
) -> Result<(
    PathBuf,
    Vec<gp_evidence::registry::KnownSource>,
    Vec<String>,
)> {
    let games = crate::roms_cmd::games_dir(games)
        .context("no games checkout: pass --games or set GP_GAMES_DIR")?;
    let file = games.join(game).join("roms.toml");
    let text = fs::read_to_string(&file).with_context(|| {
        format!(
            "no {}: is {game} a game in {}?",
            file.display(),
            games.display()
        )
    })?;
    let reg = gp_evidence::registry::Registry::from_toml(&text, &file)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let scored: Vec<String> = crate::package::Package::load(&games.join(game))
        .map(|p| {
            p.entries
                .into_iter()
                .filter(|e| e.role == "scored")
                .map(|e| e.sha256)
                .collect()
        })
        .unwrap_or_default();
    let mut sources = reg.sources;
    sources.sort_by_key(|s| (!scored.contains(&s.sha256), s.id != game));
    Ok((file, sources, scored))
}

/// Where the person's choice of a game's ROM set is kept: its id, one line.
fn choice_file(paths: &Paths, game: &str) -> Result<PathBuf> {
    Ok(super::session::game_dir(paths, game)?.join("rom-set"))
}

/// The ROM set chosen for a game, if one was.
fn chosen(paths: &Paths, game: &str) -> Option<String> {
    let t = fs::read_to_string(choice_file(paths, game).ok()?).ok()?;
    Some(t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Chooses the ROM set a game's page plays, by its id in roms.toml
/// or by a file of it (a zip or a .nes): kept for the game, so the page,
/// gp serve and gp mechanic start all play it until another is chosen. The
/// set's id.
pub(crate) fn choose_rom(
    paths: &Paths,
    games: Option<&Path>,
    game: &str,
    asked: &str,
) -> Result<String> {
    let (file, sources, _) = sets_of(games, game)?;
    let p = Path::new(asked);
    let id = if p.is_file() {
        let rom = crate::roms::Rom::read(p)?;
        sources
            .iter()
            .find(|s| s.sha256 == rom.sha256)
            .map(|s| s.id.clone())
            .with_context(|| {
                format!(
                    "{asked} (sha256 {}) isn't a set {} names",
                    rom.sha256,
                    file.display()
                )
            })?
    } else {
        sources
            .iter()
            .find(|s| s.id == asked || s.system.as_deref() == Some(asked))
            .map(|s| s.id.clone())
            .with_context(|| {
                format!(
                    "{} names no set {asked}: it has {}",
                    file.display(),
                    sources
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?
    };
    let f = choice_file(paths, game)?;
    if let Some(d) = f.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&f, format!("{id}\n"))?;
    Ok(id)
}

/// The game's ROM: the set chosen for it (see [`choose_rom`]) when it is in
/// $GP_ROM_DIR, else the scored set, else the rest in roms.toml's order,
/// found by hash. The ROM, its set's id, and every set with whether it is
/// here (for the page's picker).
pub(super) fn game_rom(
    paths: &Paths,
    games: Option<&Path>,
    game: &str,
) -> Result<(crate::roms::Rom, String, Vec<Value>)> {
    let (file, mut sources, scored) = sets_of(games, game)?;
    let picked = chosen(paths, game);
    if let Some(id) = &picked {
        sources.sort_by_key(|s| &s.id != id);
    }
    let shas: Vec<String> = sources.iter().map(|s| s.sha256.clone()).collect();
    let mut found = crate::roms::find(&shas, &[], &paths.roms)?;
    let list: Vec<Value> = sources
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "title": s.title,
                "revision": s.revision,
                "system": s.system,
                "sha256": s.sha256,
                "scored": scored.contains(&s.sha256),
                "here": found.contains_key(&s.sha256),
            })
        })
        .collect();
    for s in &sources {
        if let Some(r) = found.remove(&s.sha256) {
            return Ok((r, s.id.clone(), list));
        }
    }
    bail!(
        "no ROM in {} that {} names: add yours with gp roms add",
        paths.roms.display(),
        file.display()
    )
}

/// The ROM a clip plays on, whatever set the page's picker holds: the set
/// it was recorded on (`set`, its log's `system` or a set's id in
/// roms.toml), else the scored set (the one the corpus's clips are of),
/// else the rest in roms.toml's order. The ROM and its set's id; a set
/// that isn't in the ROM folder is refused in plain words.
pub(crate) fn clip_rom(
    paths: &Paths,
    games: Option<&Path>,
    game: &str,
    set: Option<&str>,
) -> Result<(crate::roms::Rom, String)> {
    let (file, sources, _) = sets_of(games, game)?;
    if let Some(want) = set {
        let s = sources
            .iter()
            .find(|s| s.id == want || s.system.as_deref() == Some(want))
            .with_context(|| {
                format!(
                    "the clip was recorded on {want}, a set {} doesn't name",
                    file.display()
                )
            })?;
        let mut found = crate::roms::find(std::slice::from_ref(&s.sha256), &[], &paths.roms)?;
        let r = found.remove(&s.sha256).with_context(|| {
            format!(
                "the clip was recorded on {}, which isn't in {}: add it with gp roms add",
                s.id,
                paths.roms.display()
            )
        })?;
        return Ok((r, s.id.clone()));
    }
    let shas: Vec<String> = sources.iter().map(|s| s.sha256.clone()).collect();
    let mut found = crate::roms::find(&shas, &[], &paths.roms)?;
    for s in &sources {
        if let Some(r) = found.remove(&s.sha256) {
            return Ok((r, s.id.clone()));
        }
    }
    bail!(
        "no ROM in {} that {} names: add yours with gp roms add",
        paths.roms.display(),
        file.display()
    )
}

/// GET /rom?set=SET: the bytes of the game's set `want` (its id or MAME
/// system), the one the page plays when it is that set; a set the game
/// doesn't have, or one not in the ROM folder, said in plain words.
fn set_rom(s: &Server, want: &str) -> Result<Response> {
    let Some(row) = s
        .sets
        .iter()
        .find(|r| r["id"] == json!(want) || r["system"] == json!(want))
    else {
        return Ok(Response::error(
            404,
            &format!(
                "the clip was recorded on {want}, a set {} doesn't have",
                s.game
            ),
        ));
    };
    let sha = row["sha256"].as_str().unwrap_or("");
    if sha == s.rom_sha {
        return Ok(Response::bytes(
            "application/octet-stream",
            s.rom.as_ref().clone(),
        ));
    }
    let id = row["id"].as_str().unwrap_or(want);
    let mut found = crate::roms::find(&[sha.to_owned()], &[], &s.paths.roms)?;
    match found.remove(sha) {
        Some(r) => Ok(Response::bytes("application/octet-stream", r.bytes)),
        None => Ok(Response::error(
            409,
            &format!(
                "the clip was recorded on {id}, which isn't in {}: add it with gp roms add",
                s.paths.roms.display()
            ),
        )),
    }
}

/// The set an input log was recorded on: an arcade log's `system`.
pub(crate) fn log_set(log: &str) -> Option<String> {
    gp_evidence::InputLog::parse(log)
        .ok()?
        .arcade
        .map(|a| a.system)
        .filter(|s| !s.is_empty())
}

/// The model's pictures for a ROM set: the scored set's in the usual place
/// (corpus_score::assets_of, $GP_HOME/work/assets/SOURCE); another set's
/// lifted by the same asset map, chip by chip and index by index, into
/// $GP_HOME/work/assets/SOURCE@SET, so the model draws with that set's art.
fn set_assets(
    paths: &Paths,
    game_dir: &Path,
    rom: &[u8],
    set: &str,
    scored: bool,
) -> Result<PathBuf> {
    if scored {
        return crate::corpus_score::assets_of(paths, game_dir, game_dir, None, rom);
    }
    let file = game_dir.join(gp_model::MODEL_FILE);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let model = gp_model::Model::parse(&text).with_context(|| file.display().to_string())?;
    let source = model
        .model
        .source
        .context("the model names no source to lift its pictures for")?;
    let out = paths
        .home
        .join("work")
        .join("assets")
        .join(format!("{source}@{set}"));
    crate::corpus_score::lift_into(game_dir, rom, &out)?;
    Ok(out)
}

/// The mechanic to open: the one asked for, else the one open last, else
/// the first quest log row not done.
fn mechanic_to_open(paths: &Paths, game: &str, asked: Option<&str>) -> Result<String> {
    if let Some(m) = asked {
        return Ok(m.to_owned());
    }
    if let Ok(m) = current(paths, game)
        && Session::exists(paths, game, &m)?
    {
        return Ok(m);
    }
    read_queue(&queue_file(paths, game)?)
        .iter()
        .find(|r| r["status"] != json!("done"))
        .and_then(|r| r["mechanic"].as_str().map(str::to_owned))
        .with_context(|| {
            format!("{game} has no quest log row to open: name a mechanic, as gp mechanic start {game} jump")
        })
}

/// The server's listening socket, on this machine only.
fn listen(port: u16) -> Result<TcpListener> {
    // A build the server restarted into may find its port held for a
    // moment, so it tries again for a few seconds.
    let tries = if std::env::var_os(RESTARTED).is_some() {
        50
    } else {
        1
    };
    let mut last = None;
    for _ in 0..tries {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(l) => return Ok(l),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(anyhow::Error::new(last.expect("one try at least")))
        .with_context(|| format!("port {port} is taken: give another with --port"))
}

/// Set for the build a server restarts into.
const RESTARTED: &str = "GP_MECHANIC_RESTARTED";

/// What `bin/gp` resolves to and when, and whether a build runs: gp mcp
/// follows the published gp the same way (gp_mcp::follow).
pub(crate) use gp_mcp::follow::{published_id, runs};

/// Replaces this process with `bin`, serving the same port and the
/// mechanic open now, with the options it was started with. The listening
/// socket closes with the exec and the new build binds the port again, a
/// fraction of a second later. Returns only when the exec fails.
fn restart(srv: &Server, bin: &Path, a: &Start) -> anyhow::Error {
    let mechanic = srv
        .session
        .lock()
        .expect("session lock")
        .as_ref()
        .and_then(|s| s.dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    eprintln!(
        "gp mechanic: a new build is published; restarting into {}",
        bin.display()
    );
    let mut c = std::process::Command::new(bin);
    c.args([
        "mechanic",
        "start",
        &srv.game,
        &mechanic,
        "--own-server",
        "--port",
    ])
    .arg(srv.port.to_string());
    for (flag, v) in [("--games", a.games), ("--module", a.module)] {
        if let Some(v) = v {
            c.arg(flag).arg(v);
        }
    }
    c.env(RESTARTED, "1");
    exec(c)
}

#[cfg(unix)]
pub(crate) fn exec(mut c: std::process::Command) -> anyhow::Error {
    use std::os::unix::process::CommandExt as _;
    anyhow::Error::new(c.exec())
}

/// Windows can't replace a running process with another, and the new
/// build couldn't bind the port this one holds, so --follow says so and
/// stays on this build.
#[cfg(not(unix))]
pub(crate) fn exec(c: std::process::Command) -> anyhow::Error {
    let _ = c;
    anyhow::anyhow!(
        "this system can't restart a server in place; stop gp mechanic and start it again"
    )
}

/// What the page says beside an arcade game's model on review.
const ARCADE_ART: &str = "For now an arcade game's model is drawn by tile kind, as blocks of color where the original shows the game's art.";

/// The page's server for a game, ready to answer at `port` (its own, or
/// `gp serve`'s, which mounts it at /mechanic/GAME/), with the mechanic
/// `a` asks for open: its session made when new.
pub(crate) fn prepare(paths: &Paths, a: &Start, port: u16) -> Result<(Arc<Server>, String)> {
    let repo = repo_root()?;
    let (rom, set, sets) = game_rom(paths, a.games, a.game)?;
    let platform = rom.platform;
    let scored = sets
        .iter()
        .any(|s| s["id"] == json!(set) && s["scored"] == json!(true));
    let mut server = Server::new(paths.clone(), a.game, &repo, rom.bytes, &rom.sha256, port);
    server.platform = platform;
    server.wasm = wasm_path(&repo, platform);
    server.set = set.clone();
    server.sets = sets;
    if let Some(games) = crate::roms_cmd::games_dir(a.games) {
        let game_dir = games.join(a.game);
        let mut rb = super::review::Rebuild::new(paths, &game_dir, a.game, a.module);
        rb.rom = Some((server.rom.clone(), server.rom_sha.clone()));
        // A game with no model has no pictures to lift: the page says so
        // where the model would play.
        rb.assets = set_assets(paths, &game_dir, &server.rom, &set, scored).ok();
        server.rebuild = Some(rb);
    }
    let server = Arc::new(server);
    // The playable rebuild kept as the model stands: looked at every half
    // minute, built again in the background when it is older.
    {
        let s = server.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_secs(30));
                if let Some(rb) = &s.rebuild {
                    // The game's module as its hook code now is, built
                    // here when it changed, so the preview built next
                    // plays it.
                    rb.follow(&s.paths);
                    super::live::refresh(&s.paths, &s.repo, &s.game, rb, &s.rom);
                    // The open gate cards' looks, so LOOK AT IT plays
                    // their change without a wait.
                    super::ask_look::refresh(&s.paths, &s.repo, &s.game, rb, &s.rom);
                }
            }
        });
    }
    let mechanic = server.open_mechanic(a.mechanic, a.prompt)?;
    Ok((server, mechanic))
}

/// A request to a prepared server, answered as its own server answers it.
pub(crate) fn answer(s: &Server, req: &Request) -> Response {
    handle(s, req).unwrap_or_else(|e| Response::error(500, &format!("{e:#}")))
}

/// What to tell the person's agent about a session.
pub(crate) fn agent_words(game: &str, mechanic: &str) -> String {
    format!(
        "Give your agent this: \"We're working on the {mechanic} of {game}. Run `gp mechanic show {game} {mechanic}` to see the session, answer with `gp mechanic say {game} {mechanic} \\\"...\\\"`, and keep the loop going: ask me for the clip you need next.\""
    )
}

/// `gp mechanic start --own-server`: the page on a server of its own.
pub(crate) fn start(paths: &Paths, a: &Start) -> Result<Outcome> {
    let listener = listen(a.port)?;
    let port = listener.local_addr()?.port();
    let (server, mechanic) = prepare(paths, a, port)?;
    let game = a.game;
    println!("{game} / {mechanic}: http://127.0.0.1:{port}/");
    println!("Session: {}", server.open_session()?.dir.display());
    println!("{}", agent_words(game, &mechanic));
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut server = server;
    // Accepted here only, so with none in flight no request is running:
    // the server restarts into a new published build then, never during a
    // request or a rebuild's build.
    let busy = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let link = paths.home.join("bin").join("gp");
    let mut seen = published_id(&link);
    let mut looked = std::time::Instant::now();
    listener.set_nonblocking(true)?;
    loop {
        match listener.accept() {
            Ok((conn, _)) => {
                // Accepted sockets take the listener's non-blocking flag on
                // macOS.
                let _ = conn.set_nonblocking(false);
                // Another ROM set chosen in the page: the server is made
                // again for it before the page's next request.
                if server.wants_reload() {
                    match prepare(
                        paths,
                        &Start {
                            mechanic: None,
                            prompt: None,
                            ..*a
                        },
                        port,
                    ) {
                        Ok((s, _)) => server = s,
                        Err(e) => {
                            eprintln!("gp mechanic start: the set chosen couldn't start: {e:#}")
                        }
                    }
                }
                let s = server.clone();
                let b = busy.clone();
                b.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                crate::deep_thread::spawn(move || {
                    let _ = serve_one(&s, &conn);
                    drop(conn);
                    b.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if a.follow && looked.elapsed() >= std::time::Duration::from_secs(2) {
                    looked = std::time::Instant::now();
                    let now = published_id(&link);
                    if let Some((bin, _)) = now.as_ref().filter(|_| now != seen)
                        && busy.load(std::sync::atomic::Ordering::SeqCst) == 0
                        && !super::live::building()
                    {
                        if runs(bin) {
                            let e = restart(&server, bin, a);
                            eprintln!(
                                "gp mechanic: couldn't restart into {}: {e:#}",
                                bin.display()
                            );
                        } else {
                            eprintln!(
                                "gp mechanic: {} doesn't run `--version`; staying on this build",
                                bin.display()
                            );
                        }
                        seen = now;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(_) => {}
        }
    }
}

impl Server {
    /// Opens a mechanic in the page: the one asked for, else the one open
    /// last or the quest log's first not done. A session there already, or
    /// a quest log row (whose new session gets its first turn, as a pick
    /// from the page does), else a new mechanic with the person's words.
    pub(crate) fn open_mechanic(
        &self,
        asked: Option<&str>,
        prompt: Option<&str>,
    ) -> Result<String> {
        let (paths, game) = (&self.paths, self.game.as_str());
        let mechanic = mechanic_to_open(paths, game, asked)?;
        let in_log = read_queue(&queue_file(paths, game)?)
            .iter()
            .any(|r| r["mechanic"] == json!(mechanic));
        let session = if Session::exists(paths, game, &mechanic)? || (in_log && prompt.is_none()) {
            self.session_named(&mechanic)?
        } else {
            let s = Arc::new(Session::create(
                paths,
                game,
                &mechanic,
                prompt,
                &self.rom_sha,
            )?);
            self.open
                .lock()
                .expect("open lock")
                .insert(mechanic.clone(), s.clone());
            s
        };
        *self.session.lock().expect("session lock") = Some(session);
        set_current(paths, game, &mechanic)?;
        Ok(mechanic)
    }

    /// The session open now, for `gp serve`.
    pub(crate) fn session_dir(&self) -> Result<PathBuf> {
        Ok(self.open_session()?.dir.clone())
    }
}

pub(crate) struct Server {
    /// The mechanic open in the page; picking another from the quest log
    /// swaps it.
    session: Mutex<Option<Arc<Session>>>,
    /// Every session this server has opened, by mechanic, so two requests
    /// for one mechanic share its lock.
    open: Mutex<std::collections::HashMap<String, Arc<Session>>>,
    paths: Paths,
    game: String,
    rom_sha: String,
    /// The page's files.
    page: PathBuf,
    /// The repo they are in: the preview's build script and page.
    repo: PathBuf,
    wasm: PathBuf,
    rom: Arc<Vec<u8>>,
    /// The machine the ROM is for, which picks the player module.
    platform: Platform,
    port: u16,
    /// What the review of clips on the model needs; none without a games
    /// checkout.
    rebuild: Option<super::review::Rebuild>,
    /// The ROM set played (its id in roms.toml), and every set of the game
    /// with whether it is in $GP_ROM_DIR.
    set: String,
    sets: Vec<Value>,
    /// Another set was chosen: the server is made again for it.
    reload: std::sync::atomic::AtomicBool,
    /// The corpus clips' sprite runs being scanned for the screen page.
    sprite_runs: Arc<super::sprite_runs::SpriteRuns>,
}

impl Server {
    fn new(paths: Paths, game: &str, repo: &Path, rom: Vec<u8>, rom_sha: &str, port: u16) -> Self {
        Self {
            session: Mutex::new(None),
            open: Mutex::default(),
            paths,
            game: game.to_owned(),
            rom_sha: rom_sha.to_owned(),
            page: crate::repo::page_files(repo, "mechanic"),
            repo: repo.to_path_buf(),
            wasm: wasm_path(repo, Platform::Nes),
            rom: Arc::new(rom),
            platform: Platform::Nes,
            port,
            rebuild: None,
            set: String::new(),
            sets: Vec::new(),
            reload: std::sync::atomic::AtomicBool::new(false),
            sprite_runs: Arc::default(),
        }
    }

    /// Whether another ROM set was chosen since the server was made: then
    /// whoever holds it makes it again (gp serve's mount, or the server of
    /// its own), and the page loads again.
    pub(crate) fn wants_reload(&self) -> bool {
        self.reload.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn queue_file(&self) -> Result<PathBuf> {
        queue_file(&self.paths, &self.game)
    }

    /// The session open now.
    fn open_session(&self) -> Result<Arc<Session>> {
        self.session
            .lock()
            .expect("session lock")
            .clone()
            .context("no mechanic open")
    }

    /// A mechanic's session, opened once for the server's life (made, with
    /// no turn, when it is new and in the quest log: opening a row hands
    /// nothing to the agent; [`Self::hand_off`] does).
    fn session_named(&self, m: &str) -> Result<Arc<Session>> {
        let mut open = self.open.lock().expect("open lock");
        if let Some(s) = open.get(m) {
            return Ok(s.clone());
        }
        let session = if Session::exists(&self.paths, &self.game, m)? {
            Session::open(&self.paths, &self.game, m)?
        } else {
            let q = read_queue(&self.queue_file()?);
            let Some(row) = q.iter().find(|r| r["mechanic"] == json!(m)) else {
                bail!("{m} is not in the quest log");
            };
            let note = row["note"].as_str().unwrap_or("").to_owned();
            Session::create(&self.paths, &self.game, m, Some(&note), &self.rom_sha)?
        };
        let session = Arc::new(session);
        open.insert(m.to_owned(), session.clone());
        Ok(session)
    }

    /// The person hands a row to the agent (the open row's HAND TO THE
    /// AGENT): its "Let's do" turn, which makes the row the agent's. A row
    /// whose last turn is the person's is the agent's already; nothing is
    /// added. Whether a turn was added.
    fn hand_off(&self, m: &str) -> Result<bool> {
        let q = read_queue(&self.queue_file()?);
        let Some(row) = q.iter().find(|r| r["mechanic"] == json!(m)) else {
            bail!("{m} is not in the quest log");
        };
        let session = self.session_named(m)?;
        if session
            .turns()?
            .last()
            .is_some_and(|t| t["by"] == json!("player"))
        {
            return Ok(false);
        }
        let note = row["note"].as_str().unwrap_or("");
        session
            .turn(json!({"by": "player", "text": format!("Let's do {m}: {note}"), "clips": []}))?;
        Ok(true)
    }

    /// The sealed runs' store, `$GP_HOME/sealed/GAME/sealed-run/clips/`:
    /// outside every mechanic's session, so no worker reading the sessions
    /// sees them. Kept as a session for its numbering and its lock.
    fn sealed(&self) -> Result<Arc<Session>> {
        let mut open = self.open.lock().expect("open lock");
        if let Some(s) = open.get(SEALED_KEY) {
            return Ok(s.clone());
        }
        let dir = self
            .paths
            .home
            .join("sealed")
            .join(&self.game)
            .join(SEALED_ROW);
        let s = Arc::new(Session::store(dir)?);
        open.insert(SEALED_KEY.to_owned(), s.clone());
        Ok(s)
    }

    /// What the rebuild played live needs, or the words for why there is
    /// none. An arcade game's model plays in the same interpreter preview,
    /// keyed as a cabinet, its board art drawn by the page's gp_board.wasm
    /// (issue #3).
    fn live(&self) -> std::result::Result<&super::review::Rebuild, Response> {
        self.rebuild()
    }

    /// What a clip's review on the model needs, or the words for why there
    /// is none.
    fn rebuild(&self) -> std::result::Result<&super::review::Rebuild, Response> {
        self.rebuild.as_ref().ok_or_else(|| {
            Response::error(
                404,
                "no games checkout, so no model to play: start the page with --games",
            )
        })
    }

    /// A review on the model with, on an arcade game whose model names
    /// none of its board's art, the sentence the page shows beside it
    /// (`art`): the model's side is drawn by tile kind, so no one reads
    /// its blocks as the model's art gone wrong.
    fn art_said(&self, mut v: Value) -> Value {
        if self.platform == Platform::Arcade && !self.board_art() {
            v["art"] = json!(ARCADE_ART);
        }
        v
    }

    /// Whether the game's model names its board's own art (a level's
    /// `present.board` or an entity's `board_sprite`,
    /// docs/formats/board-art.md), so its side isn't drawn by tile kind.
    fn board_art(&self) -> bool {
        self.rebuild
            .as_ref()
            .and_then(|r| std::fs::read_to_string(r.game.join("model.toml")).ok())
            .and_then(|t| gp_model::Model::parse(&t).ok())
            .is_some_and(|m| gp_look::board::names_board(&m))
    }

    /// A point-and-tell request (the person paused, boxed part of the
    /// screen and said what is wrong there) as the person's turn in the
    /// open mechanic's talk, with its `point`: where the agent reads the
    /// talk already (`gp mechanic show`), and answers with `gp mechanic
    /// say`. The turn's number and the mechanic.
    pub(crate) fn point_turn(&self, text: &str, point: Value) -> Result<(usize, String)> {
        let s = self.open_session()?;
        let n = s.turn(json!({"by": "player", "text": text, "clips": [], "point": point}))?;
        Ok((n, s.mechanic().to_owned()))
    }

    /// A tell about a clip (serve/tell.rs) echoed as the person's turn in
    /// the open mechanic's talk, with a `tell` field naming the clip and
    /// the tell's number, so the page's conversation column shows it. The
    /// turn's number and the mechanic.
    pub(crate) fn tell_turn(&self, text: &str, tell: Value) -> Result<(usize, String)> {
        let s = self.open_session()?;
        let n = s.turn(json!({"by": "player", "text": text, "clips": [], "tell": tell}))?;
        Ok((n, s.mechanic().to_owned()))
    }

    /// The session a request names with `mechanic` (the row the page had
    /// open when the person pressed A), else the one open now.
    fn target(&self, m: Option<&str>) -> Result<Arc<Session>> {
        match m {
            Some(m) => self.session_named(m),
            None => self.open_session(),
        }
    }
}

/// The person's LAND IT on row `m` of `game`'s quest log `f`, marked
/// iterating: the mark comes off, and the row goes to next to be gated as
/// one patch on one card. Another row iterating on a folder of this one's
/// (`iterating_on`) is its work too: its mark comes off and it waits in
/// line on this row, so the pieces land together and aren't cut one by
/// one. Returns the row as it is now.
pub(crate) fn land_it(f: &Path, game: &str, m: &str) -> Result<Value> {
    update_queue(f, |q| land_it_rows(q, game, m))
}

/// [`land_it`] on the rows, under the quest log's lock.
fn land_it_rows(q: &mut [Value], game: &str, m: &str) -> Result<Value> {
    let Some(r) = q.iter().find(|r| r["mechanic"] == json!(m)) else {
        bail!("{m} isn't in the quest log");
    };
    if !r["iterating"].is_string() {
        bail!("{m} isn't marked iterating: its worker lands it when its work is ready");
    }
    let on: Vec<String> = r["iterating_on"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let now = gp_mcp::asks::now_ms();
    let mut with: Vec<String> = Vec::new();
    for r in q.iter_mut() {
        let name = r["mechanic"].as_str().unwrap_or("").to_owned();
        let Some(o) = r.as_object_mut() else { continue };
        if name == m {
            continue;
        }
        let shares = o
            .get("iterating_on")
            .and_then(Value::as_array)
            .is_some_and(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .any(|p| on.iter().any(|x| x == p))
            });
        if !shares || !o.contains_key("iterating") {
            continue;
        }
        o.remove("iterating");
        o.remove("iterating_on");
        o.remove("parked");
        o.remove("blocker");
        o.remove("worker");
        o.insert("status".into(), json!("in line"));
        o.insert("waits_on".into(), json!(format!("{game}/{m}")));
        o.insert("waits_since".into(), json!(now));
        o.insert("parked_ms".into(), json!(now));
        o.insert(
            "note".into(),
            json!(format!(
                "You pressed LAND IT on {m}: this row's work lands with its, as one patch. It waits on {game}/{m}."
            )),
        );
        with.push(name);
    }
    let r = q
        .iter_mut()
        .find(|r| r["mechanic"] == json!(m))
        .expect("found above");
    let also = if with.is_empty() {
        String::new()
    } else {
        format!(" with the work of {}", with.join(", "))
    };
    let folders = if on.is_empty() {
        String::new()
    } else {
        format!(" (all of {})", on.join(", "))
    };
    if let Some(o) = r.as_object_mut() {
        o.remove("iterating");
        o.remove("iterating_on");
        o.remove("parked");
        o.remove("blocker");
        o.remove("waits_on");
        o.remove("waits_since");
        o.remove("worker");
        o.insert("status".into(), json!("next"));
        o.insert(
            "note".into(),
            json!(format!(
                "You pressed LAND IT: commit its work now as one commit{folders}{also}; the runner lands it on main when the step ends, and the play check runs after it. Don't cut it into pieces."
            )),
        );
        o.insert(
            "plain".into(),
            json!("You asked to land it: a worker puts it all on one card for your YES."),
        );
    }
    Ok(r.clone())
}

/// A quest-log row's name from the person's words: their first four words
/// of letters and digits, lower case, joined by dashes (`item` if none).
fn row_name(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(4)
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        "item".to_owned()
    } else {
        words.join("-")
    }
}

fn serve_one(s: &Server, conn: &TcpStream) -> std::io::Result<()> {
    let req = match http::read_request_up_to(conn, MAX_BODY) {
        Ok(r) => r,
        Err(http::ReadError::Bad(status, why)) => {
            return http::write_response(conn, &Response::error(status, why), false);
        }
        Err(http::ReadError::Gone) => return Ok(()),
    };
    // A watch session's event stream (crate::watch_serve) is written as it goes.
    if req.own_host(s.port)
        && let Some(done) = crate::watch_serve::stream(&req, conn)
    {
        return done;
    }
    let res = handle(s, &req).unwrap_or_else(|e| Response::error(500, &format!("{e:#}")));
    http::write_response(conn, &res, req.method == "HEAD")
}

/// The quest-log row sealed runs are reported under, and the key of their
/// store among the open sessions (no mechanic's name has a colon).
const SEALED_ROW: &str = "sealed-run";
const SEALED_KEY: &str = "sealed:";

/// A clip number from a route's middle (`/api/clips/12.log`).
fn clip_number(p: &str, prefix: &str, suffix: &str) -> Option<u64> {
    p.strip_prefix(prefix)?.strip_suffix(suffix)?.parse().ok()
}

fn handle(s: &Server, req: &Request) -> Result<Response> {
    let page = |name: &str, kind: &'static str| -> Result<Response> {
        Ok(Response::bytes(kind, fs::read(s.page.join(name))?))
    };
    if !req.own_host(s.port) {
        return Ok(Response::error(
            403,
            "this page answers only at 127.0.0.1 or localhost on its own port",
        ));
    }
    let post = req.method == "POST";
    if post && !req.same_origin(s.port) {
        return Ok(Response::error(403, "only this server's own page writes"));
    }
    // Watch sessions' routes (crate::watch_serve, docs/watch.md).
    if let Some(r) = crate::watch_serve::handle(req) {
        return r;
    }
    // RECORD VIDEO's pieces and its end (super::play_video, GitHub issue 257).
    if let Some(r) = super::play_video::route(&s.paths.home, &s.game, req) {
        return Ok(r);
    }
    match (req.method.as_str(), req.path.as_str()) {
        // The screen page is the one page (the owner, 2026-11-26: "get rid
        // of the older one"): gp serve's /mechanic/GAME/, and its root,
        // open it. The older page is gone, and its address, /index.html,
        // a link kept from before, opens the screen page too.
        ("GET" | "HEAD", "/" | "/index.html") => page("screen.html", "text/html; charset=utf-8"),
        ("GET" | "HEAD", "/nesplayer.js") => page("nesplayer.js", "text/javascript; charset=utf-8"),
        // screen.js imports it: the wait for the model's frame.
        ("GET" | "HEAD", "/model-load.js") => {
            page("model-load.js", "text/javascript; charset=utf-8")
        }
        // screen.js imports it: which game a card is for.
        ("GET" | "HEAD", "/card-game.js") => page("card-game.js", "text/javascript; charset=utf-8"),
        // screen.js imports it: how a card's words are sent.
        ("GET" | "HEAD", "/card-answer.js") => {
            page("card-answer.js", "text/javascript; charset=utf-8")
        }
        ("GET" | "HEAD", "/theme-change.js") => {
            page("theme-change.js", "text/javascript; charset=utf-8")
        }
        // screen.js imports it: point and tell (GitHub issue 211).
        ("GET" | "HEAD", "/point-tell.js") => {
            page("point-tell.js", "text/javascript; charset=utf-8")
        }
        // screen.js imports it: RECORD VIDEO and full screen (issue 257).
        ("GET" | "HEAD", "/video-record.js") => {
            page("video-record.js", "text/javascript; charset=utf-8")
        }
        // screen.js imports it: a level's clips side by side, and a clip's
        // strip of where the two differ (GitHub issues 199 and 156).
        ("GET" | "HEAD", "/clip-review.js") => {
            page("clip-review.js", "text/javascript; charset=utf-8")
        }
        ("GET" | "HEAD", "/style.css") => page("style.css", "text/css; charset=utf-8"),
        // The refinement view: the rule `gp rule` found and the last
        // `gp model refine` run on this game.
        ("GET" | "HEAD", "/refine") => page("refine.html", "text/html; charset=utf-8"),
        ("GET" | "HEAD", "/refine.js") => page("refine.js", "text/javascript; charset=utf-8"),
        ("GET" | "HEAD", "/refine.css") => page("refine.css", "text/css; charset=utf-8"),
        ("GET" | "HEAD", "/api/refine") => {
            Ok(Response::json(&crate::refine::last_run(&s.paths, &s.game)))
        }
        (_, p) if p.starts_with("/api/rule") => Ok(crate::rule_refine::route(
            &s.paths.home.join("mechanics").join(&s.game),
            req,
        )?
        .unwrap_or_else(|| Response::error(404, "not found"))),
        // The screen (mechanic/screen.html): the original and the model on
        // one screen, which the agent drives (gp_mcp::screen).
        ("GET" | "HEAD", "/screen.html") => page("screen.html", "text/html; charset=utf-8"),
        ("GET" | "HEAD", "/screen.js") => page("screen.js", "text/javascript; charset=utf-8"),
        // screen.js reads the controls as the public page does:
        // controls.js (which imports the shell's key table) on
        // gp_controls.wasm (docs/controls.md). Without these routes its
        // script doesn't load at all and the page stays on LOADING. It
        // plays a theme's scenes with scene-play.js, the model's own.
        ("GET" | "HEAD", "/controls.js" | "/shell-keys.js" | "/scene-play.js") => {
            let dir = crate::repo::page_files(&s.repo, "scripts/web/page");
            Ok(Response::bytes(
                "text/javascript; charset=utf-8",
                fs::read(dir.join(&req.path[1..]))?,
            ))
        }
        ("GET" | "HEAD", "/gp_controls.wasm") => {
            let p = controls_wasm_path(&s.wasm);
            match fs::read(&p) {
                Ok(b) => Ok(Response::bytes("application/wasm", b)),
                Err(_) => Ok(Response::error(
                    404,
                    &format!(
                        "the controls module isn't built: run scripts/web/build-play.sh (no {})",
                        p.display()
                    ),
                )),
            }
        }
        ("GET" | "HEAD", "/screen.css") => page("screen.css", "text/css; charset=utf-8"),
        // The shared looks every page loads first (docs/mechanic-page.md,
        // "Shared looks").
        ("GET" | "HEAD", "/ui.css") => page("ui.css", "text/css; charset=utf-8"),
        ("GET" | "HEAD", "/api/screen") => screen_state(s),
        ("POST", "/api/screen") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            match gp_mcp::screen::report(&s.paths.home, &s.game, &v) {
                Ok(v) => Ok(Response::json(&v)),
                Err(e) => Ok(Response::error(400, &e)),
            }
        }
        ("GET" | "HEAD", "/api/screen/clip") => screen_clip(s, req),
        ("GET" | "HEAD", "/api/screen/work-clip") => screen_work_clip(s, req),
        // A corpus clip's sprite runs, scanned off this thread and kept
        // by the clip and the model's version (super::sprite_runs).
        ("GET" | "HEAD", "/api/screen/sprite-runs") => super::sprite_runs::route(
            &s.sprite_runs,
            &s.paths,
            &s.game,
            s.rebuild.as_ref(),
            req.param("id"),
        ),
        // A picture the agent proposes for the person's theme (issue #4).
        ("GET" | "HEAD", "/picture-card.js") => {
            page("picture-card.js", "text/javascript; charset=utf-8")
        }
        ("GET" | "HEAD", "/picture-card.css") => {
            page("picture-card.css", "text/css; charset=utf-8")
        }
        // A sound change the agent proposes for the person's copy, in the
        // picture card's look.
        ("GET" | "HEAD", "/sound-card.js") => {
            page("sound-card.js", "text/javascript; charset=utf-8")
        }
        // A sprite edit the agent proposes for the person's copy, the same.
        ("GET" | "HEAD", "/sprite-card.js") => {
            page("sprite-card.js", "text/javascript; charset=utf-8")
        }
        // The pose editor's records (gp_mcp::pose).
        (_, p) if p == "/api/poses" || p.starts_with("/api/poses/") => Ok(poses_route(
            &s.paths,
            &s.game,
            &req.method,
            &p["/api/poses".len()..],
            req.param("look"),
            req.param("keep"),
            &req.body,
        )),
        ("GET" | "HEAD", "/pose-editor.js") => {
            page("pose-editor.js", "text/javascript; charset=utf-8")
        }
        // The theme's element records in the pose editor: room pieces and
        // other pictures (super::elements; GitHub issue 139).
        (_, p) if p == "/api/elements" || p.starts_with("/api/elements/") => {
            Ok(super::elements::route(&s.paths, &s.game, req))
        }
        // A candidate changed by hand (GitHub issue 142).
        ("GET" | "HEAD", "/pose-hand.js") => page("pose-hand.js", "text/javascript; charset=utf-8"),
        ("GET" | "HEAD", "/pose-elements.js") => {
            page("pose-elements.js", "text/javascript; charset=utf-8")
        }
        // The pending page (screen.html?page=pending): what of a theme
        // waits for the owner's verdict (super::pending; GitHub issue 240).
        (_, p) if p == "/api/pending" || p.starts_with("/api/pending/") => {
            Ok(super::pending::route(&s.paths, &s.game, req))
        }
        ("GET" | "HEAD", "/pending.js") => page("pending.js", "text/javascript; charset=utf-8"),
        ("GET" | "HEAD", "/pose-region.js") => {
            page("pose-region.js", "text/javascript; charset=utf-8")
        }
        // The pose editor's own modules: each reference's control and the
        // prompt's left-behind tags, and a pose cut into its parts.
        ("GET" | "HEAD", "/pose-refs.js") => page("pose-refs.js", "text/javascript; charset=utf-8"),
        ("GET" | "HEAD", "/pose-parts.js") => {
            page("pose-parts.js", "text/javascript; charset=utf-8")
        }
        // The composed view, the layer editor and the PROMPTS list (GitHub
        // issue 95).
        ("GET" | "HEAD", "/pose-layers.js") => {
            page("pose-layers.js", "text/javascript; charset=utf-8")
        }
        // The remake panel (GitHub issue 115, landing 5).
        ("GET" | "HEAD", "/pose-remake.js") => {
            page("pose-remake.js", "text/javascript; charset=utf-8")
        }
        ("GET" | "HEAD", "/api/themes") => Ok(Response::json(&themes(s))),
        // THEMES's own routes (crate::theme_serve).
        (_, p) if p.starts_with("/api/themes/") && s.rebuild.is_some() => {
            let r = s
                .rebuild
                .as_ref()
                .map(|r| r.game.clone())
                .unwrap_or_default();
            let at = crate::theme_serve::At {
                paths: &s.paths,
                game: &s.game,
                dir: &r,
            };
            crate::theme_serve::route(&at, req)
                .unwrap_or_else(|| Ok(Response::error(404, "not found")))
        }
        // The game's ROM sets: the one played and every one with whether
        // it is here; a POST {set} chooses another.
        ("GET" | "HEAD", "/api/rom") => Ok(Response::json(
            &json!({"set": s.set, "sha256": s.rom_sha, "sets": s.sets}),
        )),
        // An error the page showed the person: the loop files it as a
        // tools row of its own (crate::trouble).
        ("POST", "/api/trouble") => {
            let v: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let text = v["text"].as_str().unwrap_or("").trim();
            if text.is_empty() {
                return Ok(Response::error(400, "say what the page showed (text)"));
            }
            let place = v["where"].as_str().unwrap_or("");
            Ok(Response::json(&crate::trouble::from_page(
                &s.paths, &s.game, text, place,
            )?))
        }
        ("POST", "/api/rom") => {
            let v: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let want = v["set"].as_str().unwrap_or("");
            let Some(row) = s.sets.iter().find(|r| r["id"] == json!(want)) else {
                return Ok(Response::error(
                    404,
                    &format!("{} has no set {want}", s.game),
                ));
            };
            if row["here"] != json!(true) {
                return Ok(Response::error(
                    409,
                    &format!(
                        "{want} isn't in {}: add it with gp roms add",
                        s.paths.roms.display()
                    ),
                ));
            }
            fs::create_dir_all(super::session::game_dir(&s.paths, &s.game)?)?;
            fs::write(choice_file(&s.paths, &s.game)?, format!("{want}\n"))?;
            if want != s.set {
                s.reload.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(Response::json(
                &json!({"set": want, "reload": want != s.set}),
            ))
        }
        ("GET" | "HEAD", "/gp_play.wasm") => {
            if !s.wasm.is_file() {
                return Ok(Response::error(
                    404,
                    &format!(
                        "the player isn't built: run scripts/web/build-play.sh{} (no {})",
                        if s.platform == Platform::Arcade {
                            " --arcade"
                        } else {
                            ""
                        },
                        s.wasm.display()
                    ),
                ));
            }
            Ok(Response::bytes("application/wasm", fs::read(&s.wasm)?))
        }
        // The ROM the page plays; ?set=SET (a set's id or MAME system), the
        // set a clip was recorded on, which the page replays it on whatever
        // set its picker holds.
        ("GET" | "HEAD", "/rom") => match req.param("set").filter(|v| !v.is_empty()) {
            None => Ok(Response::bytes(
                "application/octet-stream",
                s.rom.as_ref().clone(),
            )),
            Some(want) => set_rom(s, want),
        },
        // The arcade sets gp knows (the games' roms.toml chip rows), which
        // the page hands its board player (gp_sets_load) before the zip.
        ("GET" | "HEAD", "/roms.toml") => Ok(Response::bytes(
            "text/plain; charset=utf-8",
            gp_arcade::romset::known_roms_toml().into_bytes(),
        )),
        ("GET" | "HEAD", "/api/session") => {
            let mut st = s.open_session()?.state()?;
            // While no agent connected to gp mcp this week, the page says
            // how to connect one (gp_mcp::clients).
            if let Some(o) = st.as_object_mut() {
                let now = gp_mcp::asks::now_ms();
                let line = gp_mcp::clients::no_agent(&s.paths.home, now);
                o.insert("no_agent".into(), json!(line));
            }
            Ok(Response::json(&st))
        }
        ("GET" | "HEAD", "/api/working") => working(s, req.param("mechanic")),
        // Every quest-log row's clips and talk, for the screen page's list
        // under the screens, where the person comments on a row or a clip:
        // a row with no session has none (none is made here).
        ("GET" | "HEAD", "/api/screen/clips") => {
            let mut out = Vec::new();
            for r in read_queue(&s.queue_file()?) {
                let Some(m) = r["mechanic"].as_str() else {
                    continue;
                };
                if !Session::exists(&s.paths, &s.game, m).unwrap_or(false) {
                    continue;
                }
                let session = Session::open(&s.paths, &s.game, m)?;
                let talk = session.turns()?;
                // The row's status line and whose turn it is, so YOUR TURN
                // can show a question its agent asked with an ANSWER box.
                let busy = super::session::busy_of(session.busy_file().as_ref(), &talk);
                let waiting = super::session::waiting_for(&talk);
                out.push(
                    json!({"mechanic": m, "clips": session.clips()?, "talk": talk,
                    "busy": busy, "waiting_for": waiting}),
                );
            }
            Ok(Response::json(&json!({"mechanics": out})))
        }
        ("GET" | "HEAD", p) if clip_number(p, "/api/clips/", ".log").is_some() => {
            let n = clip_number(p, "/api/clips/", ".log").unwrap_or(0);
            let session = s.target(req.param("mechanic"))?;
            if !session.dir.join(format!("clips/{n:03}.toml")).is_file() {
                return Ok(Response::error(404, "no such clip"));
            }
            let (log, _) = clip_paths::full_log(&s.paths.home, &session.dir, n)?;
            Ok(Response::bytes(
                "text/plain; charset=utf-8",
                log.into_bytes(),
            ))
        }
        // The original's random draws over a clip as the page saw them
        // when it was recorded (docs/formats/draws.md's text form).
        ("GET" | "HEAD", p) if clip_number(p, "/api/clips/", ".draws").is_some() => {
            let n = clip_number(p, "/api/clips/", ".draws").unwrap_or(0);
            let session = s.target(req.param("mechanic"))?;
            match fs::read(session.dir.join(format!("clips/{n:03}.draws"))) {
                Ok(b) => Ok(Response::bytes("text/plain; charset=utf-8", b)),
                Err(_) => Ok(Response::error(404, "no draws kept with this clip")),
            }
        }
        ("GET" | "HEAD", "/api/live") => {
            // The demo's lines (`gp mechanic demo`) from `after` on: the page
            // plays them as they come.
            let after: usize = req.param("after").and_then(|a| a.parse().ok()).unwrap_or(0);
            let f = s.open_session()?.dir.join("live.ndjson");
            let lines: Vec<Value> = fs::read_to_string(f)
                .unwrap_or_default()
                .lines()
                .skip(after)
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect();
            Ok(Response::json(&json!({"lines": lines})))
        }
        // A clip played on the model beside the original ([`super::review`]):
        // made on first ask, which takes as long as scoring the clip.
        ("GET" | "HEAD", p) if clip_number(p, "/api/clips/", "/review.json").is_some() => {
            let n = clip_number(p, "/api/clips/", "/review.json").unwrap_or(0);
            let session = s.target(req.param("mechanic"))?;
            if !session.dir.join(format!("clips/{n:03}.toml")).is_file() {
                return Ok(Response::error(404, "no such clip"));
            }
            let Some(r) = &s.rebuild else {
                return Ok(Response::error(
                    404,
                    "no games checkout, so no model to review on: start the page with --games",
                ));
            };
            match super::review::review(&s.paths, r, &session.dir, n) {
                Ok(v) => Ok(Response::json(&s.art_said(v))),
                Err(e) => Ok(Response::error(409, &format!("{e:#}"))),
            }
        }
        ("GET" | "HEAD", p) if p.starts_with("/api/clips/") && p.contains("/review/") => {
            let rest = &p["/api/clips/".len()..];
            let Some((n, name)) = rest
                .split_once("/review/")
                .and_then(|(n, name)| Some((n.parse::<u64>().ok()?, name)))
            else {
                return Ok(Response::error(404, "no such picture"));
            };
            let session = s.target(req.param("mechanic"))?;
            match super::review::picture(&session.dir, n, name) {
                Some(b) => Ok(Response::bytes("image/png", b)),
                None => Ok(Response::error(404, "no such picture")),
            }
        }
        // What the agents are doing in every topic of the game, for the
        // watch panel ([`super::watch::game_view`]); `?mechanic=` is the one
        // open in the page.
        ("GET" | "HEAD", "/api/watch") => {
            let open = s.target(req.param("mechanic"))?;
            let game = super::session::game_dir(&s.paths, &s.game)?;
            let name = open.dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
            Ok(Response::json(&super::watch::game_view(&game, name)))
        }
        ("GET" | "HEAD", p) if p.starts_with("/api/watch/files/") => {
            let name = &p["/api/watch/files/".len()..];
            let found = match req.param("topic") {
                Some(t) => {
                    super::watch::topic_file(&super::session::game_dir(&s.paths, &s.game)?, t, name)
                }
                None => super::watch::file(&s.target(req.param("mechanic"))?.dir, name),
            };
            match found {
                Some((kind, bytes)) => Ok(Response::bytes(kind, bytes)),
                None => Ok(Response::error(404, "no such pinned file")),
            }
        }
        // A stored path's log, for a request's PLAY FROM HERE (gp mechanic
        // triage): the page replays it to the request's frame.
        ("GET" | "HEAD", p) if p.starts_with("/api/paths/") => {
            let sha = &p["/api/paths/".len()..];
            match clip_paths::read_path(&s.paths.home, sha) {
                Ok(log) => Ok(Response::bytes(
                    "text/plain; charset=utf-8",
                    log.to_text().into_bytes(),
                )),
                Err(e) => Ok(Response::error(404, &format!("{e:#}"))),
            }
        }
        ("POST", "/api/paths") => {
            // A real-input log from power-on, kept once by its hash: the whole
            // log, or `base` (a path already stored) and the frames after it.
            let v: Value = serde_json::from_slice(&req.body)?;
            let home = &s.paths.home;
            let (path, frames) = match (v["base"].as_str(), v["tail"].as_str(), v["log"].as_str()) {
                (Some(b), Some(t), _) => {
                    let tail = gp_evidence::input_log::InputLog::parse(t)
                        .map_err(|e| anyhow::anyhow!("the tail: {e}"))?;
                    clip_paths::extend_path(home, b, &tail.frames)?
                }
                (_, _, Some(l)) => clip_paths::put_path(home, l)?,
                _ => return Ok(Response::error(400, "send {log} or {base, tail}")),
            };
            // `warm`: a frame a clip is about to start from (the page sends
            // it when a recording starts). The replay to it runs now, in the
            // background, and leaves the start the hand-off's state hash
            // reads.
            if let Some(w) = v["warm"].as_u64() {
                let (home, rom, sha) = (home.clone(), s.rom.clone(), path.clone());
                crate::deep_thread::spawn(move || {
                    let _ = clip_paths::original_at(&home, &rom, &sha, w as usize);
                });
            }
            Ok(Response::json(&json!({"path": path, "frames": frames})))
        }
        ("POST", "/api/clips") => post_clip(s, &serde_json::from_slice(&req.body)?),
        // A report from play (super::play_report, GitHub issue 211).
        ("POST", "/api/report") => post_report(s, &serde_json::from_slice(&req.body)?),
        ("POST", "/api/talk") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            let clips: Vec<u64> = v["clips"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_u64).collect())
                .unwrap_or_default();
            let mut t =
                json!({"by": "player", "text": v["text"].as_str().unwrap_or(""), "clips": clips});
            if let Some(c) = v["choice"].as_u64() {
                t["choice"] = json!(c);
            }
            // The model's pick the person saw, and whether they agreed:
            // the record of how often it is right.
            if let Some(l) = v["laya"].as_str() {
                t["laya"] = json!(l);
                t["agreed"] = json!(v["text"].as_str() == Some(l));
            }
            let text = v["text"].as_str().unwrap_or("").to_owned();
            let session = s.target(v["mechanic"].as_str())?;
            // A plain yes on a row asking to confirm a look is CONFIRM: the
            // runner locks it, no worker (crate::approved::confirm).
            let qf = s.queue_file()?;
            let me = session.mechanic().to_owned();
            let q = read_queue(&qf);
            let row = q.iter().find(|r| r["mechanic"] == json!(me));
            let yes = crate::approved::says_yes(&text);
            let confirms = yes && row.is_some_and(crate::approved::confirmable);
            let (n, again) = session.turn_once(t)?;
            if confirms {
                let looks = crate::approved::saved_looks(None, &s.game);
                crate::approved::confirm(&qf, &s.game, &looks, &me, &text, true)?;
            }
            Ok(Response::json(
                &json!({"turn": n, "again": again, "confirmed": confirms}),
            ))
        }
        // CONFIRM on a row asking the person to confirm a look: their yes,
        // which gp serve's runner locks with no worker.
        ("POST", "/api/confirm") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            let m = v["mechanic"].as_str().context("mechanic")?;
            let looks = crate::approved::saved_looks(None, &s.game);
            match crate::approved::confirm(&s.queue_file()?, &s.game, &looks, m, "CONFIRM", false) {
                Ok(r) => Ok(Response::json(&json!({"mechanic": m, "row": r}))),
                Err(e) => Ok(Response::error(409, &format!("{e:#}"))),
            }
        }
        // LAND IT on a row marked iterating: the person says to gate it now.
        // The mark comes off and the row goes to next, to be gated as one
        // patch on one card (gp_mcp::iterating refused it till now).
        ("POST", "/api/land-it") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            let m = v["mechanic"].as_str().context("mechanic")?;
            match land_it(&s.queue_file()?, &s.game, m) {
                Ok(r) => Ok(Response::json(&json!({"mechanic": m, "row": r}))),
                Err(e) => Ok(Response::error(409, &format!("{e:#}"))),
            }
        }
        // A new quest-log row from the person's words (the screen page's NEW
        // ITEM): named from its first words, made unique, status "next" and
        // the words as its note, so `next` drives it from now on.
        ("POST", "/api/screen/row") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            let text = v["text"].as_str().unwrap_or("").trim().to_owned();
            if text.is_empty() {
                return Ok(Response::error(400, "say what the item is"));
            }
            let f = s.queue_file()?;
            let name = update_queue(&f, |q| {
                let base = row_name(&text);
                let mut name = base.clone();
                let mut k = 2;
                while q.iter().any(|r| r["mechanic"] == json!(name)) {
                    name = format!("{base}-{k}");
                    k += 1;
                }
                q.push(json!({"mechanic": name, "status": "next", "note": text, "by": "person"}));
                Ok(name)
            })?;
            Ok(Response::json(&json!({"mechanic": name})))
        }
        ("POST", "/api/handoff") => {
            let v: Value = serde_json::from_slice(&req.body)?;
            let m = v["mechanic"].as_str().context("mechanic")?;
            if !read_queue(&s.queue_file()?)
                .iter()
                .any(|r| r["mechanic"] == json!(m))
            {
                return Ok(Response::error(404, "not in the quest log"));
            }
            let added = s.hand_off(m)?;
            Ok(Response::json(&json!({"mechanic": m, "again": !added})))
        }
        ("POST", "/api/pick") => {
            // The person picked a mechanic from the quest log: open its
            // session (made if new) in the page. Nothing goes to the agent
            // and no status changes; HAND TO THE AGENT (/api/handoff) does
            // that.
            let v: Value = serde_json::from_slice(&req.body)?;
            let m = v["mechanic"].as_str().context("mechanic")?;
            if !read_queue(&s.queue_file()?)
                .iter()
                .any(|r| r["mechanic"] == json!(m))
            {
                return Ok(Response::error(404, "not in the quest log"));
            }
            let session = s.session_named(m)?;
            set_current(&s.paths, &s.game, m)?;
            *s.session.lock().expect("session lock") = Some(session);
            Ok(Response::json(&json!({"mechanic": m})))
        }
        ("GET" | "HEAD", p) if clip_number(p, "/api/clips/", ".rebuild.json").is_some() => {
            let n = clip_number(p, "/api/clips/", ".rebuild.json").unwrap_or(0);
            let session = s.target(req.param("mechanic"))?;
            if !session.dir.join(format!("clips/{n:03}.toml")).is_file() {
                return Ok(Response::error(404, "no such clip"));
            }
            let rb = match s.rebuild() {
                Ok(rb) => rb,
                Err(r) => return Ok(r),
            };
            match super::review::review(&s.paths, rb, &session.dir, n) {
                Ok(v) => Ok(Response::json(&s.art_said(super::review::as_rebuild(
                    &v,
                    n,
                    session.mechanic(),
                )))),
                Err(e) => Ok(Response::error(409, &format!("{e:#}"))),
            }
        }
        ("GET" | "HEAD", p) if clip_number(p, "/api/clips/", ".measure.json").is_some() => {
            let n = clip_number(p, "/api/clips/", ".measure.json").unwrap_or(0);
            let f = s
                .target(req.param("mechanic"))?
                .dir
                .join(format!("clips/{n:03}.measure.json"));
            if !f.is_file() {
                return Ok(Response::error(
                    404,
                    "not measured: gp mechanic contacts writes a clip's measurements, and it isn't in gameprinter yet",
                ));
            }
            Ok(Response::bytes("application/json", fs::read(f)?))
        }
        ("POST", "/api/clips/stage") => {
            // Whether a clip about to be handed off spans a stage: the page
            // then offers to seal it, as the default.
            let v: Value = serde_json::from_slice(&req.body)?;
            let inputs =
                gp_evidence::input_log::InputLog::parse(v["inputs"].as_str().context("inputs")?)
                    .map_err(|e| anyhow::anyhow!("the clip's inputs: {e}"))?;
            Ok(Response::json(&stage_span(
                s,
                v["path"].as_str().context("path")?,
                v["start"].as_u64().context("start")? as usize,
                &inputs,
            )?))
        }
        // The sealed runs, private to the person: read only when the page's
        // sealed view asks, and nothing about them is written or kept.
        ("GET" | "HEAD", "/api/sealed") => {
            let runs: Vec<Value> = sealed_runs(&s.paths.home, &s.game)
                .into_iter()
                .map(|(id, toml)| {
                    let t: toml::Table = fs::read_to_string(&toml)
                        .ok()
                        .and_then(|t| toml::from_str(&t).ok())
                        .unwrap_or_default();
                    json!({"id": id, "start": t.get("start").and_then(|v| v.as_integer()),
                           "frames": t.get("frames").and_then(|v| v.as_integer()),
                           "note": t.get("note").and_then(|v| v.as_str())})
                })
                .collect();
            Ok(Response::json(&json!({"runs": runs})))
        }
        ("GET" | "HEAD", p) if p.starts_with("/api/sealed/") => {
            let rest = &p["/api/sealed/".len()..];
            let (id, what) = rest.split_once('.').unwrap_or((rest, ""));
            let Some((_, toml)) = sealed_runs(&s.paths.home, &s.game)
                .into_iter()
                .find(|(i, _)| i == id)
            else {
                return Ok(Response::error(404, "no such sealed run"));
            };
            match what {
                "log" => Ok(Response::bytes(
                    "text/plain; charset=utf-8",
                    sealed_log(&s.paths.home, &toml)?.into_bytes(),
                )),
                "rebuild.json" => Ok(Response::error(
                    409,
                    "a sealed run on the model waits for gp sealed (being ported in gameprinter-wt-port1): the review keeps its pictures beside the clip, and nothing of a sealed run may be kept",
                )),
                _ => Ok(Response::error(404, "a sealed run has .log")),
            }
        }
        ("GET" | "HEAD", "/api/rebuild/scores") => scores(s),
        // The rebuild played live: the interpreter preview of the game's
        // model, built on request into $GP_HOME/work/mechanic-preview/GAME/
        // and driven by the page.
        // A gate card's look (`ask`): the model as the card's patch would
        // leave it, built and played beside main's (super::ask_look).
        ("GET" | "HEAD", "/api/rebuild/status") => match (s.live(), req.param("ask")) {
            (Ok(_), Some(id)) => {
                let v = super::ask_look::status(&s.paths, &s.game, id);
                Ok(Response::json(&v))
            }
            (Ok(rb), None) => {
                let v = super::live::status(&s.paths, &s.repo, &s.game, rb);
                Ok(Response::json(&v))
            }
            (Err(r), _) => Ok(r),
        },
        ("GET" | "HEAD", "/api/rebuild/profiles") => match s.live() {
            Ok(rb) => Ok(Response::json(&super::live::profiles(
                &s.paths, &s.game, rb,
            )?)),
            Err(r) => Ok(r),
        },
        ("POST", "/api/rebuild/build") => match s.live() {
            Ok(rb) => {
                let v: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                if let Some(id) = v["ask"].as_str() {
                    return Ok(build_look(s, rb, id));
                }
                if let Err(e) = super::live::build(&s.paths, &s.repo, &s.game, rb, &s.rom) {
                    return Ok(Response::error(409, &format!("{e:#}")));
                }
                Ok(Response::json(&super::live::status(
                    &s.paths, &s.repo, &s.game, rb,
                )))
            }
            Err(r) => Ok(r),
        },
        ("POST", "/api/rebuild/start") => match s.live() {
            Ok(main) => {
                let v: Value = serde_json::from_slice(&req.body)?;
                let ask = match v["ask"].as_str() {
                    Some(id) => match super::ask_look::rebuild(&s.paths, &s.game, main, id) {
                        Ok(r) => Some(r),
                        Err(e) => return Ok(Response::error(409, &format!("{e:#}"))),
                    },
                    None => None,
                };
                let rb = ask.as_ref().unwrap_or(main);
                match super::live::start(
                    &s.paths,
                    rb,
                    &s.rom,
                    v["path"].as_str().context("path")?,
                    v["frame"].as_u64().context("frame")?,
                    v["later"].as_bool().unwrap_or(false),
                ) {
                    Ok(v) => Ok(Response::json(&v)),
                    Err(e) => Ok(Response::error(409, &format!("{e:#}"))),
                }
            }
            Err(r) => Ok(r),
        },
        // An arcade model sounds through the board's own sound CPU, which
        // the rebuild's frame runs from the player (the same build as
        // /gp_play.wasm), the sets gp knows and the session's ROM, which
        // the page hands it (`__gpRom`, mechanic/screen.js).
        ("GET" | "HEAD", "/rebuild/gp_arcade_play.wasm") if s.platform == Platform::Arcade => {
            match fs::read(&s.wasm) {
                Ok(b) => Ok(Response::bytes("application/wasm", b)),
                Err(_) => Ok(Response::error(
                    404,
                    "the arcade player isn't built: run scripts/web/build-play.sh --arcade",
                )),
            }
        }
        ("GET" | "HEAD", "/rebuild/lift/sources.toml") => Ok(Response::bytes(
            "text/plain; charset=utf-8",
            gp_arcade::romset::known_roms_toml().into_bytes(),
        )),
        // A gate card's look's preview: the arcade player and the sets gp
        // knows as main's, the rest from the look's build.
        ("GET" | "HEAD", p) if p.starts_with("/rebuild-ask/") => {
            let rest = &p["/rebuild-ask/".len()..];
            let name = rest.split_once('/').map_or("", |(_, n)| n);
            if name == "gp_arcade_play.wasm" && s.platform == Platform::Arcade {
                return Ok(match fs::read(&s.wasm) {
                    Ok(b) => Response::bytes("application/wasm", b),
                    Err(_) => Response::error(404, "the arcade player isn't built"),
                });
            }
            if name == "lift/sources.toml" {
                return Ok(Response::bytes(
                    "text/plain; charset=utf-8",
                    gp_arcade::romset::known_roms_toml().into_bytes(),
                ));
            }
            super::ask_look::file(&s.paths, &s.repo, &s.game, rest)
        }
        ("GET" | "HEAD", p) if p.starts_with("/rebuild/") => {
            super::live::file(&s.paths, &s.repo, &s.game, &p["/rebuild/".len()..])
        }
        _ => Ok(Response::error(404, "not found")),
    }
}

/// `POST /api/rebuild/build` with `ask`: a gate card's look built
/// ([`super::ask_look`]), and its status.
fn build_look(s: &Server, rb: &super::review::Rebuild, id: &str) -> Response {
    match super::ask_look::build(&s.paths, &s.repo, &s.game, rb, &s.rom, id) {
        Ok(()) => Response::json(&super::ask_look::status(&s.paths, &s.game, id)),
        Err(e) => Response::error(409, &format!("{e:#}")),
    }
}

/// The scoring pipeline's status for REVIEW REBUILD's clip picker and its
/// refinement panel, `$GP_HOME/work/refine/GAME/status.json`, with its time
/// so the page redraws only when it changes. A sealed row is left out.
fn scores(s: &Server) -> Result<Response> {
    let f = s
        .paths
        .home
        .join("work/refine")
        .join(&s.game)
        .join("status.json");
    let Ok(meta) = fs::metadata(&f) else {
        return Ok(Response::json(&json!({"status": null})));
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    let mut v: Value = serde_json::from_str(&fs::read_to_string(&f)?)
        .with_context(|| format!("reading {}", f.display()))?;
    let shown = |m: &str| !m.starts_with("sealed");
    for k in ["rows", "clips"] {
        if let Some(a) = v[k].as_array_mut() {
            a.retain(|r| shown(r["mechanic"].as_str().unwrap_or("sealed")));
        }
    }
    Ok(Response::json(&json!({"status": v, "mtime": mtime})))
}

/// Whether a clip spans a stage: the stage the game's observe.toml
/// `[level]` reads (its RAM byte and the names of its values) moves from
/// one to another during it, as a clear does. On an arcade game the byte
/// is the main CPU's, read from gp-arcade at each frame of the clip.
fn stage_span(
    s: &Server,
    path: &str,
    start: usize,
    inputs: &gp_evidence::InputLog,
) -> Result<Value> {
    let Some(games) = s.rebuild.as_ref().map(|r| r.game.clone()) else {
        return Ok(json!({"spans": false, "why": "no games checkout"}));
    };
    let Some((addr, names)) = level_key(&games.join("observe.toml")) else {
        return Ok(json!({"spans": false, "why": "the game's observe.toml names no stage"}));
    };
    if s.platform == Platform::Arcade {
        let mut o = clip_paths::original_at(&s.paths.home, &s.rom, path, start)?;
        return Ok(spans_of(&stages_on(&mut o, addr, &names, inputs)?));
    }
    let mut nes = clip_paths::nes_at(&s.paths.home, &s.rom, path, start)?;
    // Only RAM is read: no pictures.
    nes.set_video(false);
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut note = |nes: &gp_nes::Nes, at: usize| {
        let v = nes.wram()[usize::from(addr) & 0x7ff];
        if let Some(l) = names.get(&v)
            && seen.last().is_none_or(|(p, _)| p != l)
        {
            seen.push((l.clone(), at));
        }
    };
    note(&nes, 0);
    for (i, f) in inputs.frames.iter().enumerate() {
        nes.step(*f)?;
        note(&nes, i + 1);
    }
    Ok(spans_of(&seen))
}

/// The stages a clip passes through, each with the frame it starts on.
fn spans_of(seen: &[(String, usize)]) -> Value {
    json!({
        "spans": seen.len() >= 2,
        "stages": seen.iter().map(|(l, f)| json!({"stage": l, "from": f})).collect::<Vec<_>>(),
    })
}

/// The stages the original passes through over `inputs`, read from its
/// `ram[addr]` before the first frame and after each: on either platform,
/// through the runtime's own selector.
fn stages_on(
    o: &mut crate::original::OriginalRuntime,
    addr: u16,
    names: &std::collections::HashMap<u8, String>,
    inputs: &gp_evidence::InputLog,
) -> Result<Vec<(String, usize)>> {
    use gp_runtime::Runtime as _;
    let sel = format!("ram[{addr:#06x}]");
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut note = |o: &crate::original::OriginalRuntime, at: usize| -> Result<()> {
        let v = o
            .query(&sel)
            .map_err(anyhow::Error::msg)?
            .first()
            .and_then(|e| e.value.as_int())
            .with_context(|| format!("{sel} reads no number"))?;
        if let Some(l) = names.get(&(v as u8))
            && seen.last().is_none_or(|(p, _)| p != l)
        {
            seen.push((l.clone(), at));
        }
        Ok(())
    };
    note(o, 0)?;
    for (i, f) in crate::run::frames(inputs).into_iter().enumerate() {
        o.step(&[f]).map_err(anyhow::Error::msg)?;
        note(o, i + 1)?;
    }
    Ok(seen)
}

/// An observe.toml's `[level]`: the RAM byte and each value's name.
fn level_key(file: &Path) -> Option<(u16, std::collections::HashMap<u8, String>)> {
    let t: toml::Table = toml::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let level = t.get("level")?.as_table()?;
    let addr = u16::try_from(level.get("ram")?.as_array()?.first()?.as_integer()?).ok()?;
    let mut names = std::collections::HashMap::new();
    for pair in level.get("names")?.as_array()? {
        let pair = pair.as_array()?;
        let (v, name) = (pair.first()?.as_str()?, pair.get(1)?.as_str()?);
        let v = u8::from_str_radix(v.trim_start_matches("0x"), 16).ok()?;
        names.insert(v, name.to_owned());
    }
    Some((addr, names))
}

/// The pose editor's routes on a theme's run folder (`?look=THEME`;
/// docs/mechanic-page.md, "The pose editor"): `api/poses` lists the
/// poses, `api/poses/CELL` gives one with its candidates,
/// `api/poses/CELL/SHA.png` a candidate's picture and
/// `api/poses/CELL/original.png` the original frame at 4x; a POST to
/// `api/poses/CELL/generate` (`{"prompt": WORDS}`) keeps that whole prompt
/// as the pose's and makes it again on its own, in the background, as the
/// run's last enhance run made it (`gp theme generate`, the same ledger),
/// and a POST to `api/poses/CELL/approve` (`{"sha256": SHA}`, default the
/// last) puts that candidate into the theme and locks it. For the whole
/// run: `api/poses/recipe-check`, `api/poses/prune` (`keep`: its ?keep=N)
/// and `api/poses/remake`.
fn poses_route(
    paths: &Paths,
    game: &str,
    method: &str,
    rest: &str,
    look: Option<&str>,
    keep: Option<&str>,
    body: &[u8],
) -> Response {
    use gp_mcp::pose;
    let Some(theme) = look.filter(|t| !t.is_empty()) else {
        return Response::error(400, "say which theme's poses (?look=THEME)");
    };
    // A theme is a folder's name, as a game is: it goes into paths.
    if !super::name_ok(theme) {
        return Response::error(400, "that is no theme's name");
    }
    // A home with no run folder of the theme is made from the pose run
    // the theme's source keeps (GitHub issue 129): the home is working
    // space, and the source has all but the pictures of the original's
    // shape. The reply that made it says so once, as `seeded`.
    let seeded = if super::name_ok(game) {
        crate::theme_pose::seeded(paths, game, theme, None)
    } else {
        None
    };
    let run = pose::run_dir(&paths.home, game, theme);
    let parts: Vec<&str> = rest.trim_start_matches('/').split('/').collect();
    let show = |cell: &str| {
        // The pictures the pose's next call sends, as the run's options
        // say now (owner 2026-11-29: the face was dropped but @server still
        // showed): @orig, @outline with --silhouette, and each TAG=FILE.
        let refs = pose_sent(&run, cell);
        // A layered pose's approved words are compared with the prompt it
        // composes with those references (GitHub issue 111).
        let mut v = pose::show_sent(&run, cell, Some(&refs));
        // A pose that composes its prompt from the theme's layers (GitHub
        // issue 95): the prompt shown is the composed one, with each
        // part's layer beside it.
        if let Some(view) = gp_mcp::layers::view(&run, cell, &|c| pose_sent(&run, c)) {
            v["prompt"] = view["text"].clone();
            v["layered"] = view;
        }
        if let Ok(a) = enhance_args(&run) {
            let mine = pose_settings(&run, cell);
            let run_tags = run_ref_tags(&a);
            if let Some(l) = &mine.look {
                v["look"] = json!(l);
            }
            if let Some(f) = &mine.face {
                v["face"] = json!(f);
            }
            // The form of the hint sheet its @look is, where the theme
            // sends one: gp theme pose make holds it against its plan.
            if mine.look.is_some() && gp_mcp::layers::read(&run).is_some_and(|l| l.theme.look_sheet)
            {
                v["hint"] = json!(hint_form(&run, cell));
            }
            v["extra"] = json!(mine.extra);
            // The pose's own picked picture as @own: whether it is sent,
            // and whether the pose has one to send (GitHub issue 110).
            v["own_on"] = json!(mine.own);
            v["own_can"] = json!(pose::own_picture(&run, cell).is_some());
            v["outline_on"] = json!(mine.outline.unwrap_or(a.silhouette));
            v["run_refs_on"] = json!(mine.run_refs);
            v["run_tags"] = json!(run_tags);
            // A reference the prompt names and the call doesn't send (a
            // sentence left when its reference was taken off), said before
            // GENERATE; it stops nothing.
            v["dangling"] = json!(pose::dangling(v["prompt"].as_str().unwrap_or(""), &refs));
            v["refs"] = json!(refs);
        }
        // The figure's parts, for the editor's picture of the pose as the
        // game draws it (a part can be another part's picture flipped).
        let (parts, part_size) = pose_parts(&run, cell);
        v["parts"] = parts;
        v["part_size"] = part_size;
        v["ref_files"] = json!(ref_files(&run));
        // The longest prompt each model the editor offers takes, so the
        // page counts against gp's own numbers and keeps none of its own.
        v["limits"] = POSE_MODELS
            .iter()
            .map(|m| ((*m).to_owned(), json!(crate::theme_runway::prompt_limit(m))))
            .collect::<serde_json::Map<String, Value>>()
            .into();
        // The model the run's own calls go to: what the editor ticks for
        // a pose no call has made yet (GitHub issue 115, landing 4).
        v["run_model"] = json!(run_model(&run));
        v["pose_refs"] = json!(pose_refs(&run, cell));
        v["shared_pictures"] = json!(pose_shared(&run, cell));
        v["cast"] = cast_view(&run, cell);
        v["making"] = fs::read_to_string(making_path(&run, cell))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        // The decision that the pose's approved picture stays (`[kept]`,
        // `gp theme pose keep`; GitHub issue 129): the record's own table
        // is `kept` already; here whether it still stands, what moved when
        // it doesn't, what it was decided against, and one line in the
        // words `gp theme pose recipe-check` says it with.
        if let Some(r) = pose::read(&run, cell)
            && let Some(s) = pose::standing(&run, &r)
        {
            v["kept_stands"] = json!(s.stands());
            v["kept_fallen"] = json!(s.fallen);
            v["kept_against"] = json!(s.decision.against());
            v["kept_line"] = json!(match pose::checked_decision(&run, &r) {
                (Some(words), _) => {
                    format!("{}, {words}", crate::theme_catalogue::KEPT_AS_APPROVED)
                }
                (None, fallen) => fallen.unwrap_or_default(),
            });
        }
        // What is built from the pose now: the theme's pictures of it, and
        // the element records that take it, with the ones that wait to be
        // built again (the approval card's `drawn`, `undrawn` and
        // `waiting`, at any time).
        // While the pose is being made the page asks once a second, and
        // this reads art.txt and every element record of the source: the
        // reply then has no `built`, and the page keeps the lines it has.
        // The reply that ends the GENERATE has it again.
        if !(v["making"]["state"] == "making" && making_now(&run, cell)) {
            let theme_dir = super::live::own_themes(paths, game)
                .into_iter()
                .find(|(id, _)| id == theme)
                .map(|(_, d)| d);
            v["built"] = super::approve_card::built_from(
                &run,
                cell,
                &pose_pictures(&run, cell),
                theme_dir.as_deref(),
                theme_src(game, theme, theme_dir.as_deref()).as_deref(),
            );
        }
        // A GENERATE this server isn't running any more (gp serve restarted
        // under it) is no longer being made (owner 2026-11-29: R16 and S01
        // looked stuck after a publish restarted gp serve).
        if v["making"]["state"] == "making" && !making_now(&run, cell) {
            v["making"] = json!({"state": "failed", "why": "gp serve restarted while it was being made: its call may have finished at Runway; GENERATE again, or ask the agent to pick it up from the ledger without paying again"});
        }
        if let Some(s) = &seeded {
            v["seeded"] = json!(s.words());
        }
        // The pose's open request for changes (gp theme picture mark;
        // GitHub issue 142): its marks and the words its next call adds.
        v["marks"] = crate::theme_picture_hand::open_view(&run, cell);
        v
    };
    match (method, parts.as_slice()) {
        // The theme's poses. Each says whether this server is making it
        // now, for the pose workspace's rail (GitHub issue 115, landing 3),
        // and whether the run keeps a record of it, which tells the theme's
        // characters' poses from every other sprite of the game (landing
        // 4). `run_model` is the model the run's own calls go to.
        ("GET" | "HEAD", [""]) => {
            // For the remake panel (landing 5): `made_with`, the model of
            // the pose's approved recipe, else of its picked candidate, else
            // of its last; `anchor_of`, the poses that take their look from
            // it (a look anchor has some); and `credits`, what the run's
            // newest picture of each model cost.
            let mut v = pose::list(&run);
            if let Some(s) = &seeded {
                v["seeded"] = json!(s.words());
            }
            let cells: Vec<String> = v["poses"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p["cell"].as_str().map(str::to_owned))
                .collect();
            let looks: Vec<(String, Option<String>)> = cells
                .iter()
                .map(|c| (c.clone(), pose::look_of(&run, c)))
                .collect();
            let mut credits: BTreeMap<String, (u64, u32)> = BTreeMap::new();
            for p in v["poses"].as_array_mut().into_iter().flatten() {
                let cell = p["cell"].as_str().unwrap_or_default().to_owned();
                let record = pose::read(&run, &cell);
                let cands = pose::candidates(&run, &cell);
                for c in &cands {
                    let at = credits.entry(c.model.clone()).or_insert((0, c.credits));
                    if c.made_ms >= at.0 {
                        *at = (c.made_ms, c.credits);
                    }
                }
                let recipe = record
                    .as_ref()
                    .filter(|r| r.approved)
                    .and_then(|r| r.approved_recipe.as_ref())
                    .map(|a| a.model.clone())
                    .filter(|m| POSE_MODELS.contains(&m.as_str()));
                let picked = record
                    .as_ref()
                    .map(|r| r.picked.clone())
                    .unwrap_or_default();
                let made_with = recipe
                    .or_else(|| {
                        cands
                            .iter()
                            .find(|c| !picked.is_empty() && c.sha256 == picked)
                            .map(|c| c.model.clone())
                    })
                    .or_else(|| cands.last().map(|c| c.model.clone()))
                    .unwrap_or_default();
                let anchor_of: Vec<&String> = looks
                    .iter()
                    .filter(|(c, l)| *c != cell && l.as_deref() == Some(cell.as_str()))
                    .map(|(c, _)| c)
                    .collect();
                // A pose kept as approved by decision, for the rail's
                // mark: `stands`, or `fallen` once what it was decided
                // against moved (GitHub issue 129).
                if let Some(s) = record.as_ref().and_then(|r| pose::standing(&run, r)) {
                    p["kept"] = json!(if s.stands() { "stands" } else { "fallen" });
                }
                p["making"] = json!(making_now(&run, &cell));
                p["record"] = json!(record.is_some());
                p["made_with"] = json!(made_with);
                p["anchor_of"] = json!(anchor_of);
            }
            v["credits"] = json!(
                credits
                    .into_iter()
                    .map(|(m, (_, c))| (m, c))
                    .collect::<BTreeMap<String, u32>>()
            );
            v["run_model"] = json!(run_model(&run));
            v["actors"] = pose_actors(&run, &mut v);
            Response::json(&v)
        }
        // A character's shared words (character-description-in-every-pose):
        // its template, its description, its look anchor and outline, kept
        // once for all its poses.
        ("GET" | "HEAD", ["characters"]) => {
            Response::json(&json!({"characters": pose::characters(&run)}))
        }
        ("GET" | "HEAD", ["characters", name]) => match pose::read_character(&run, name) {
            Some(c) => Response::json(&json!(c)),
            None => Response::error(404, &format!("no character {name} is kept")),
        },
        ("POST", ["characters", name]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let had = pose::read_character(&run, name).unwrap_or_default();
            let text = |k: &str, was: &str| v[k].as_str().unwrap_or(was).to_owned();
            let c = pose::Character {
                name: (*name).to_owned(),
                template: text("template", &had.template),
                description: text("description", &had.description),
                look_line: text("look_line", &had.look_line),
                look: if v.get("look").is_some() {
                    v["look"]
                        .as_str()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                } else {
                    had.look
                },
                outline: if v.get("outline").is_some() {
                    v["outline"].as_bool()
                } else {
                    had.outline
                },
            };
            match pose::write_character(&run, &c) {
                Ok(()) => Response::json(&json!(c)),
                Err(e) => Response::error(409, &e),
            }
        }
        // The theme's prompt layers (GitHub issue 95; gp_mcp::layers): the
        // PROMPTS list, a layer saved for every pose that uses it, a draft
        // kept or dropped, older words brought back. None of them makes a
        // call: a pose composes from the new words at its next GENERATE.
        ("GET" | "HEAD", ["prompts"]) => Response::json(&prompts_overview(&run)),
        ("POST", ["prompts", what @ ("save" | "draft" | "restore")]) => {
            use gp_mcp::layers;
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let Some(key) = v["key"].as_str().filter(|k| !k.is_empty()) else {
                return Response::error(400, "say which layer (key)");
            };
            let done = match *what {
                "save" => match v["text"].as_str() {
                    Some(t) => layers::save(&run, key, t, "person")
                        // A saved layer's draft is done with.
                        .and_then(|_| layers::set_draft(&run, key, None, None)),
                    None => Err("say the layer's words (text)".to_owned()),
                },
                "draft" => layers::set_draft(&run, key, v["text"].as_str(), v["cell"].as_str()),
                _ => match v["sha256"].as_str() {
                    Some(sha) => layers::restore(&run, key, sha, "person").map(|_| ()),
                    None => Err("say which version (sha256)".to_owned()),
                },
            };
            match done {
                Ok(()) => Response::json(&prompts_overview(&run)),
                Err(e) => Response::error(409, &e),
            }
        }
        ("POST", [cell, "own"]) => {
            // The pose's own parts of its composed prompt: its pose
            // sentence, its additions, the shared parts it leaves out or
            // words for itself, its scene and character.
            match serde_json::from_slice::<gp_mcp::layers::Own>(body)
                .map_err(|e| format!("the pose's own parts: {e}"))
                .and_then(|own| gp_mcp::layers::set_own(&run, cell, &own))
            {
                Ok(_) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        ("POST", [cell, "keep-draft"]) => {
            // KEEP FOR THIS POSE ONLY: a layer's draft becomes this pose's
            // own wording of that part, and the draft is dropped.
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            match gp_mcp::layers::keep_draft_for(&run, cell, v["key"].as_str().unwrap_or("")) {
                Ok(_) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        ("POST", [cell, "line"]) => {
            // The pose's own words, the one part of a character's pose
            // edited per pose.
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let had = pose::read(&run, cell)
                .map(|r| r.character)
                .unwrap_or_default();
            match pose::set_pose_line(
                &run,
                cell,
                v["character"].as_str().unwrap_or(&had),
                v["pose_line"].as_str().unwrap_or(""),
            ) {
                Ok(_) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        // Three flows of a theme's run that had no control on the page
        // (GitHub issue 115): the recipe check, the prune of old
        // candidates, and a remake of poses beside what they have.
        ("GET" | "HEAD" | "POST", ["recipe-check" | "prune" | "remake", ..])
            if !fs::exists(&run).unwrap_or(false) =>
        {
            Response::error(404, &format!("{theme}: no run of that theme"))
        }
        ("GET" | "HEAD", ["recipe-check"]) => {
            // Read by the rule `gp theme pose recipe-check` reads by: the
            // pose run the theme's source keeps, else the home's (GitHub
            // issue 129). `place` says which.
            let theme_dir = super::live::own_themes(paths, game)
                .into_iter()
                .find(|(id, _)| id == theme)
                .map(|(_, d)| d);
            let (at, place) = match theme_src(game, theme, theme_dir.as_deref())
                .filter(|s| pose::has_source_run(s))
            {
                Some(s) => (pose::source_run(&s), crate::theme_catalogue::PLACE_SOURCE),
                None => (run.clone(), crate::theme_catalogue::PLACE_HOME),
            };
            let mut v = recipe_check_reply(&at);
            v["run"] = json!(at);
            v["place"] = json!(place);
            Response::json(&v)
        }
        ("GET" | "HEAD", ["prune"]) => {
            let Ok(keep) = keep.map_or(Ok(0), str::parse::<usize>) else {
                return Response::error(
                    400,
                    "keep: how many of the newest older candidates each pose keeps, a number",
                );
            };
            match prune_reply(&run, keep, false) {
                Ok(v) => Response::json(&v),
                Err(e) => Response::error(500, &e),
            }
        }
        ("POST", ["prune"]) => prune_write(
            &run,
            &serde_json::from_slice(body).unwrap_or(Value::Null),
            &crate::theme_pose::prune_home_only_words(game, theme),
        ),
        ("POST", ["remake"]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            match remake_start(paths, &run, &v) {
                Ok(v) => Response::json(&v),
                Err((status, e)) => Response::error(status, &e),
            }
        }
        ("GET" | "HEAD", ["remake", id]) => match remake_show(&run, id) {
            Some(v) => Response::json(&v),
            None => Response::error(404, &format!("no remake {id} of this run")),
        },
        ("GET" | "HEAD", [cell]) => {
            // The original is made when first asked for (GitHub issue
            // 140), and the reply says why when it can't be.
            let why = pose_original(&run, cell, Some(&bank_ctx(paths, game, theme, &run))).err();
            let mut v = show(cell);
            if let Some(e) = why {
                v["original_why"] = json!(e);
            }
            Response::json(&v)
        }
        ("GET" | "HEAD", [cell, "original.png"]) => {
            match pose_original(&run, cell, Some(&bank_ctx(paths, game, theme, &run)))
                .and_then(|f| fs::read(f).map_err(|e| e.to_string()))
            {
                Ok(b) => Response::bytes("image/png", b),
                Err(e) => Response::error(404, &e),
            }
        }
        ("POST", [cell, "generate"]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            // A look anchor is made again only when the person said so for
            // it (`"anchor": true`, sent after the page asked them, naming
            // the poses that follow it): its next picture is what each of
            // those poses copies (GitHub issue 106). Nothing is kept or
            // sent without it.
            let follow = pose::followers(&run, cell);
            if !follow.is_empty() && v["anchor"] != true {
                return Response::error(
                    409,
                    &format!(
                        "{cell} is a look anchor: {} pose{} their look from it ({}), and would copy its new picture. To make it again all the same, send \"anchor\": true",
                        follow.len(),
                        if follow.len() == 1 {
                            " takes"
                        } else {
                            "s take"
                        },
                        follow.join(", ")
                    ),
                );
            }
            // A pose of several colour banks with none said is no one
            // character yet: no call is made for it (GitHub issue 137).
            if let Err(e) = piece_bank(&run, &bank_ctx(paths, game, theme, &run), cell) {
                return Response::error(409, &format!("{cell}: {e}. No call was made"));
            }
            // A pose is its actor's (GitHub issue 169): the actor the page
            // names (`"actor"`), else the one whose pictures it is. A cell
            // whose picture draws another actor's sprite is refused, so a
            // pose made for one actor can't land in another's bank.
            if let Some(e) = pose_actor_refusal(&run, cell, v["actor"].as_str()) {
                return Response::error(409, &format!("{e}. No call was made"));
            }
            let models: Vec<String> = v["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m.as_str().map(str::to_owned))
                .collect();
            // A character's pose sends its pose line alone; its prompt is
            // made of its character's words and that line.
            // A pose composed from the theme's layers sends its own parts
            // (its pose sentence and additions), and `try` names a layer
            // whose draft this one call composes with.
            let layered = gp_mcp::layers::of(&run, cell).is_some();
            let words = match v["pose_line"].as_str() {
                _ if layered => Words::Own {
                    pose: v["pose"].as_str().map(str::to_owned),
                    extra: v["extra"].as_str().map(str::to_owned),
                    prompt: v["prompt"].as_str().map(str::to_owned),
                    try_layer: v["try"]
                        .as_str()
                        .filter(|k| !k.is_empty())
                        .map(str::to_owned),
                },
                Some(l) => Words::PoseLine(
                    v["character"].as_str().map_or_else(
                        || {
                            pose::read(&run, cell)
                                .map(|r| r.character)
                                .unwrap_or_default()
                        },
                        str::to_owned,
                    ),
                    l.to_owned(),
                ),
                None => Words::Prompt(v["prompt"].as_str().unwrap_or("").to_owned()),
            };
            // What made the call, for its candidate's line: gp theme pose
            // make says `make` (GitHub issue 177).
            let origin = match v["origin"].as_str() {
                Some("make") => "make",
                _ => "generate",
            };
            match pose_generate(
                paths,
                &run,
                cell,
                &words,
                &models,
                !follow.is_empty(),
                origin,
            ) {
                Ok(()) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        ("POST", [cell, "refs"]) => {
            // The pose's own references, one change a call: only the field
            // named changes and the rest stay as kept ([`pose_refs_change`]).
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            // A pose's own picture is its picked candidate's: one never
            // approved has none to send.
            if v["own"] == true && pose::own_picture(&run, cell).is_none() {
                return Response::error(
                    409,
                    &format!(
                        "{cell} has no approved or picked picture of its own to send as @own: approve one first"
                    ),
                );
            }
            match pose_refs_change(&run, cell, &v) {
                Ok(said) => {
                    let mut s = show(cell);
                    for (k, x) in said.as_object().into_iter().flatten() {
                        s[k] = x.clone();
                    }
                    Response::json(&s)
                }
                Err(e) => Response::error(500, &e),
            }
        }
        ("POST", [cell, "figure-box"]) => {
            // Where the pose's figure is in its original (`{"box": [x, y,
            // w, h]}` in the original's own pixels, or `{"box": null}` to
            // clear it): its next call and its next APPROVE place the
            // figure by it. No call is made. Refused on an approved pose.
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let to = match &v["box"] {
                Value::Null if v.get("box").is_some() => None,
                b => match serde_json::from_value::<[u32; 4]>(b.clone()) {
                    Ok(b) => Some(b),
                    Err(_) => {
                        return Response::error(
                            400,
                            "say the figure's box as {\"box\": [x, y, w, h]} in the original's pixels, or {\"box\": null} to clear it",
                        );
                    }
                },
            };
            match pose::set_figure_box(&run, cell, to) {
                Ok(_) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        ("POST", [cell, "unlock"]) => {
            // An approved pose opened again to be redone (owner 2026-11-29:
            // how can i redo one that is already approved); its history and
            // the theme's picture stay until another is approved.
            match pose::read(&run, cell) {
                Some(mut r) if r.approved => {
                    r.approved = false;
                    match pose::write(&run, &r) {
                        Ok(()) => {
                            // An approved pose's record changed: the
                            // reply says where it is, in the home alone or,
                            // for a linked run, in the theme's source.
                            let mut v = show(cell);
                            if pose::linked_source(&run).is_none() {
                                v["home_only"] = json!(pose::home_only_approval_words(game, theme));
                            }
                            Response::json(&v)
                        }
                        Err(e) => Response::error(500, &e),
                    }
                }
                _ => Response::json(&show(cell)),
            }
        }
        // One region of a candidate changed and the rest kept (GitHub
        // issue 265): the pending page's EDIT A REGION. `{"sha256",
        // "boxes": [[x, y, w, h]], "words", "count", "dry_run", "redo",
        // "palette"}` is what `gp theme pose edit` takes, and this is that
        // command: with `dry_run` it answers the cost and the picture with
        // the region tinted and makes no call; without, the press is the
        // owner's yes to the cost shown, one paid call is made, and each
        // result waits as a new round. `redo` is the owner's word for a
        // pose that is approved. Nothing is approved here.
        ("POST", [cell, "edit"]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let boxes: Vec<String> = v["boxes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| {
                    let n: Vec<u64> = b.as_array()?.iter().filter_map(Value::as_u64).collect();
                    (n.len() == 4).then(|| format!("{},{},{},{}", n[0], n[1], n[2], n[3]))
                })
                .collect();
            if boxes.is_empty() {
                return Response::error(
                    400,
                    "an edit names its region: {\"boxes\": [[x, y, w, h]]}",
                );
            }
            let dry = v["dry_run"] == true;
            let preview = run.join("poses").join(format!(
                ".edit-preview-{}-{}.png",
                pose::safe(cell),
                std::process::id()
            ));
            let model = v["model"].as_str().unwrap_or("ideogram_4_6");
            let e = crate::theme_pose_edit::Edit {
                game,
                theme,
                cell,
                from: v["sha256"].as_str(),
                boxes: &boxes,
                mask: None,
                keep_ground: v["keep_ground"] != false,
                words: v["words"].as_str().unwrap_or(""),
                model,
                quality: v["quality"].as_str().unwrap_or("medium"),
                count: v["count"].as_u64().map_or(2, |n| n.min(8) as u32),
                palette: v["palette"].as_str().filter(|p| !p.trim().is_empty()),
                redo: v["redo"] == true,
                snap: v["snap"] != false,
                parts: &[],
                colours: &[],
                element: false,
                result: None,
                task: None,
                credits: None,
                preview: dry.then_some(preview.as_path()),
                run: Some(&run),
                api: crate::theme_runway::API,
                poll_ms: 4000,
            };
            let out = crate::theme_pose_edit::run(paths, &e, dry, true);
            let shown = fs::read(&preview).ok();
            let _ = fs::remove_file(&preview);
            match out {
                Ok(o) => {
                    let mut j = o.json;
                    j["says"] = json!(o.text);
                    if let Some(b) = shown {
                        use base64::Engine as _;
                        j["preview"] = json!(format!(
                            "data:image/png;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(b)
                        ));
                    }
                    Response::json(&j)
                }
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        ("POST", [cell, "approve"]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            // Approved into the theme the page shows (?look), not the theme
            // the run cuts its pieces through, which must draw the game's
            // own pictures (owner 2026-11-29: R02 was sent the enhanced
            // bartender as its original).
            // With it, the board's colour banks.
            let (into, banks) = approve_target(paths, game, theme);
            // The game's folder in the games checkout, where the approval's
            // card brings it (row approve-writes-into-the-repo-theme).
            let game_dir = crate::theme_template::games_root()
                .map(|r| r.join(game))
                .filter(|d| d.is_dir() && super::name_ok(game));
            let repo = game_dir.as_deref().map(|d| RepoTheme {
                home: &paths.home,
                game,
                game_dir: d,
                theme,
            });
            // A press on the pending page (`"by": "page"`) names its
            // picture and the picture it saw approved (`seen_approved`,
            // null for none), is refused when the run moved on since, and
            // is kept as the owner's verdict (crate::theme_verdicts;
            // GitHub issue 240).
            // The pose editor's APPROVE (`"by": "editor"`) is kept as a
            // verdict too, with no check of what it saw: the editor shows
            // the pose as it is (GitHub issue 244: approvals given again
            // in the editor left no line, so the list couldn't say who
            // approved again or why).
            let by = v["by"].as_str().filter(|b| *b == "page" || *b == "editor");
            let round = match (by, v["sha256"].as_str()) {
                (Some("page"), Some(sha)) => match crate::theme_verdicts::may_approve(
                    &run,
                    cell,
                    sha,
                    v["seen_approved"].as_str(),
                ) {
                    Ok(r) => Some(r),
                    Err(e) => return Response::error(409, &e),
                },
                (Some("page"), None) => {
                    return Response::error(400, "a press names its picture: {\"sha256\"}");
                }
                (Some(_), Some(sha)) => gp_mcp::pose::candidates(&run, cell)
                    .iter()
                    .find(|c| c.sha256 == sha)
                    .map(|c| c.round),
                _ => None,
            };
            match pose_approve(
                &run,
                cell,
                v["sha256"].as_str(),
                into.as_deref(),
                banks.as_ref(),
                repo.as_ref(),
            ) {
                Ok((card, not_written)) => {
                    let mut out = show(cell);
                    let patch = card["patch"].as_str().unwrap_or_default().to_owned();
                    out["repo_card"] = card;
                    out["not_written"] = json!(not_written);
                    if let (Some(by), Some(round), Some(sha)) = (by, round, v["sha256"].as_str()) {
                        let line = crate::theme_verdicts::Verdict {
                            patch,
                            ..crate::theme_verdicts::approved(
                                cell,
                                "",
                                sha,
                                round,
                                v["words"].as_str().unwrap_or_default(),
                                by,
                                not_written,
                            )
                        };
                        match crate::theme_verdicts::append(&run, &line) {
                            Ok(()) => out["verdict"] = json!(line),
                            Err(e) => out["verdict_error"] = json!(format!("{e:#}")),
                        }
                    }
                    Response::json(&out)
                }
                Err(e) => Response::error(409, &e),
            }
        }
        ("GET" | "HEAD", [cell, "thumb.png"]) => {
            let theme_dir = super::live::own_themes(paths, game)
                .into_iter()
                .find(|(id, _)| id == theme)
                .map(|(_, d)| d);
            match theme_dir
                .and_then(|d| pose_now(&run, &d, cell))
                .or_else(|| pose_thumb_made(&run, cell))
            {
                Some(b) => Response::bytes("image/png", b),
                None => Response::error(404, &format!("{cell} has no picture yet")),
            }
        }
        // The character's own choices, one for all its poses: its look
        // (`{"look": CELL}`, or null for none) and its ground
        // (`{"ground": NAME}`). No call is made.
        ("POST", [cell, "cast"]) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let Some((name, _, poses)) = gp_mcp::layers::cast_of(&run, cell) else {
                return Response::error(409, &format!("{cell} is no kept character's pose"));
            };
            let mut done: Result<(), String> = Ok(());
            if v.get("look").is_some() {
                done = match v["look"].as_str() {
                    Some(l) if !poses.iter().any(|p| p == l) => {
                        Err(format!("{l} is not one of {name}'s poses"))
                    }
                    Some(l) if picked_picture(&run, l).is_none() => Err(format!(
                        "{l} has no picture yet: a look is a pose that has one"
                    )),
                    Some(l) => gp_mcp::layers::set_look(&run, l, true).map(|_| ()),
                    None => gp_mcp::layers::set_look(&run, cell, false).map(|_| ()),
                };
            }
            if let (Ok(()), Some(g)) = (&done, v["ground"].as_str()) {
                done = gp_mcp::layers::set_ground(&run, &name, g);
            }
            match done {
                Ok(()) => Response::json(&show(cell)),
                Err(e) => Response::error(409, &e),
            }
        }
        // A pose's picked picture, and the hint sheet it makes on its
        // character's ground (GitHub issue 222).
        ("GET" | "HEAD", [cell, "picked.png"]) => {
            match picked_picture(&run, cell).and_then(|f| fs::read(f).ok()) {
                Some(b) => Response::bytes("image/png", b),
                None => Response::error(404, &format!("{cell} has no picture yet")),
            }
        }
        ("GET" | "HEAD", [cell, "hint.png"]) => {
            match picked_picture(&run, cell)
                .and_then(|f| crate::theme_hint::sheet_file(&run, cell, &f))
                .and_then(|f| fs::read(f).ok())
            {
                Some(b) => Response::bytes("image/png", b),
                None => Response::error(404, &format!("{cell} has no picture to cut a hint from")),
            }
        }
        ("GET" | "HEAD", [cell, "ref", tag]) => match pose_ref(&run, cell, tag) {
            Some(b) => Response::bytes("image/png", b),
            None => Response::error(404, &format!("{cell} sends no picture @{tag}")),
        },
        ("GET" | "HEAD", [cell, "orig.png"]) => match pose_thumb_made(&run, cell) {
            Some(b) => Response::bytes("image/png", b),
            None => Response::error(404, &format!("{cell} has no picture yet")),
        },
        // A candidate changed by hand, with no call (GitHub issue 142):
        // each the `gp theme picture` command named, with --write.
        (
            "POST",
            [
                cell,
                what @ ("nudge" | "upload" | "pixel-edit" | "pixel-back" | "marks"),
            ],
        ) => {
            let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            match hand_route(paths, game, theme, &run, cell, what, &v) {
                Ok(o) => {
                    let mut out = show(cell);
                    out["hand"] = o.json;
                    out["hand"]["says"] = json!(o.text);
                    Response::json(&out)
                }
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        // A candidate's raw picture, the model's own before gp snapped it
        // (GitHub issue 181), by the sha256 its `raw` setting names.
        ("GET" | "HEAD", [cell, "raw", file]) if file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            if sha.is_empty() || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Response::error(400, "a raw picture is named by its sha256");
            }
            match fs::read(crate::theme_snap::raw_path(&run, cell, sha)) {
                Ok(b) => Response::bytes("image/png", b),
                Err(_) => Response::error(404, &format!("{cell} keeps no raw picture {sha}")),
            }
        }
        ("GET" | "HEAD", [cell, file]) if file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            match fs::read(pose::picture(&run, cell, sha)) {
                Ok(b) => Response::bytes("image/png", b),
                Err(_) => Response::error(404, &format!("{cell} has no candidate {sha}")),
            }
        }
        _ => Response::error(404, "no such pose route"),
    }
}

/// One of the pose editor's hand changes (GitHub issue 142), as the `gp
/// theme picture` command of the same name runs it with --write:
///
/// - `nudge` (`{"sha256", "by": [DX, DY], "scale": PERCENT}`, in the
///   candidate picture's pixels): `gp theme picture nudge`.
/// - `upload` (`{"png": BASE64 or a data URL, "name"}`): `gp theme picture
///   upload`.
/// - `pixel-edit` (`{"sha256", "editor"}`): `gp theme picture edit
///   --open`, its folder in the reply's `dir`.
/// - `pixel-back` (`{"dir"}`): `gp theme picture edited`.
/// - `marks` (`{"sha256", "marks": [{"at": [X, Y]} or {"box": [X, Y, W,
///   H]}, with "note"], "words"}`, or `{"clear": true}`): `gp theme picture
///   mark`.
fn hand_route(
    paths: &Paths,
    game: &str,
    theme: &str,
    run: &Path,
    cell: &str,
    what: &str,
    v: &Value,
) -> anyhow::Result<crate::Outcome> {
    use crate::theme_picture_hand as hand;
    let sha = v["sha256"].as_str().filter(|s| !s.is_empty());
    match what {
        "nudge" => {
            let n = |i: usize| {
                v["by"][i]
                    .as_i64()
                    .and_then(|x| i32::try_from(x).ok())
                    .unwrap_or(0)
            };
            let scale = v["scale"]
                .as_u64()
                .and_then(|x| u32::try_from(x).ok())
                .unwrap_or(100);
            hand::pose_nudge(run, cell, sha, [n(0), n(1)], scale, true)
        }
        "upload" => {
            use base64::Engine as _;
            let data = v["png"].as_str().unwrap_or_default();
            let data = data.split_once(";base64,").map_or(data, |(_, b)| b);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(data.trim())
                .map_err(|e| anyhow::anyhow!("say the picture as {{\"png\": BASE64}}: {e}"))?;
            let name = v["name"].as_str().unwrap_or("");
            hand::pose_add(
                run,
                cell,
                &bytes,
                gp_mcp::pose_hand::ORIGIN_UPLOADED,
                None,
                name,
                true,
            )
        }
        "pixel-edit" => {
            let editor = v["editor"].as_str().unwrap_or("pixelorama");
            let mut o = hand::edit_out(paths, game, theme, cell, sha, editor, None, None)?;
            let dir = std::path::PathBuf::from(o.json["dir"].as_str().unwrap_or_default());
            let opened = hand::open_editor(&dir)?;
            o.text.push_str(&opened);
            o.json["opened"] = json!(opened);
            Ok(o)
        }
        "pixel-back" => {
            let dir = v["dir"].as_str().unwrap_or_default();
            // Only a folder `edit` wrote under the home's work area.
            let root = paths.home.join("work").join("picture-edits");
            let dir = Path::new(dir);
            if dir.as_os_str().is_empty()
                || !dir.starts_with(&root)
                || dir
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                anyhow::bail!("say the folder EDIT IN wrote, under {}", root.display());
            }
            hand::edited(paths, dir, None, true)
        }
        _ => {
            if v["clear"] == true {
                return hand::mark_clear(run, cell, "page", true);
            }
            let marks = v["marks"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(i, m)| {
                    let nums = |k: &str| -> Option<Vec<u32>> {
                        m[k].as_array().map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_u64().and_then(|x| u32::try_from(x).ok()))
                                .collect()
                        })
                    };
                    gp_mcp::pose_hand::Mark {
                        n: i as u32 + 1,
                        at: nums("at").and_then(|a| <[u32; 2]>::try_from(a).ok()),
                        area: nums("box").and_then(|a| <[u32; 4]>::try_from(a).ok()),
                        note: m["note"].as_str().unwrap_or("").to_owned(),
                    }
                })
                .collect();
            hand::mark(
                run,
                cell,
                sha,
                marks,
                v["words"].as_str().unwrap_or(""),
                "page",
                true,
            )
        }
    }
}

/// The pose editor's routes for a test of another module (`gp theme pose
/// make`'s), in this process: the reply's status and its JSON.
#[cfg(test)]
pub(crate) fn poses_route_in_test(
    paths: &Paths,
    game: &str,
    theme: &str,
    method: &str,
    rest: &str,
    body: &Value,
) -> (u16, Value) {
    let r = poses_route(
        paths,
        game,
        method,
        rest,
        Some(theme),
        None,
        body.to_string().as_bytes(),
    );
    (
        r.status,
        serde_json::from_slice(&r.body).unwrap_or(Value::Null),
    )
}

/// What makes the calls of `run`'s poses in a test, in place of gp theme
/// generate's run.
#[cfg(test)]
pub(crate) fn maker_in_test(run: &Path, maker: Maker) {
    let mut all = REMAKE_MAKERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(r, _)| r != run);
    all.push((run.to_owned(), maker));
}

/// The models the pose editor's GENERATE offers (mechanic/pose-editor.js,
/// MODELS).
const POSE_MODELS: [&str; 6] = [
    "gpt_image_2",
    "nano_banana_2.1",
    "seedream5.5",
    "gemini_image3.1_flash",
    "gen4_image",
    "gen4_image_turbo",
];

/// The tags of the run's own reference pictures (`--face`, `--character`,
/// `--shape`, `--with`), as its last enhance run named them.
fn run_ref_tags(a: &crate::theme_generate::GenerateArgs) -> Vec<String> {
    a.face
        .iter()
        .chain(&a.character)
        .chain(&a.shape)
        .chain(&a.with)
        .filter_map(|kv| kv.split_once('=').map(|(t, _)| t.to_owned()))
        .collect()
}

/// The references a pose's next call sends, by tag, as the run's options
/// and the pose's own settings say now: @orig always, @outline with
/// --silhouette, the run's pictures, its look, its face, its extra
/// pictures and each other pose it sends. `["orig"]` for a run with no
/// enhance options kept.
pub(crate) fn pose_sent(run: &Path, cell: &str) -> Vec<String> {
    pose_sent_set(run, cell, None)
}

/// [`pose_sent`] for the pose as it would be with its `@outline` and its
/// `@look` set as `set` says (whether the outline goes, and the pose whose
/// picked picture goes as the look) and all else as kept. Nothing is
/// written: `gp theme pose make` plans with it before it changes a pose.
pub(crate) fn pose_sent_set(
    run: &Path,
    cell: &str,
    set: Option<(bool, Option<&str>)>,
) -> Vec<String> {
    let mut refs = vec!["orig".to_owned()];
    let Ok(a) = enhance_args(run) else {
        return refs;
    };
    let mut mine = pose_settings(run, cell);
    if let Some((outline, look)) = set {
        mine.outline = Some(outline);
        mine.look = look.map(str::to_owned);
    }
    if mine.outline.unwrap_or(a.silhouette) {
        refs.push("outline".to_owned());
    }
    if mine.run_refs {
        refs.extend(run_ref_tags(&a));
    }
    if mine.look.is_some() {
        refs.push("look".to_owned());
    }
    if mine.face.is_some() {
        refs.push("face".to_owned());
    }
    if mine.own && gp_mcp::pose::own_picture(run, cell).is_some() {
        refs.push("own".to_owned());
    }
    for (tag, _) in mine.extra.iter().filter_map(|e| extra_file(run, e)) {
        refs.push(tag);
    }
    for p in pose_refs(run, cell) {
        refs.push(format!("pose_{p}"));
    }
    refs
}

/// The form of the hint sheet a pose's `@look` is, by name: the pose's
/// own, else its character's, else the theme's, and `figure` where none
/// says.
pub(crate) fn hint_form(run: &Path, cell: &str) -> String {
    let f = gp_mcp::layers::look_form_of(run, cell);
    match f.trim() {
        "head" => "head",
        "colours" | "colors" => "colours",
        _ => "figure",
    }
    .to_owned()
}

/// The CHARACTER section of a pose: what its character keeps for all its
/// poses (its look, its ground), its poses with whether each has a picture,
/// and how the theme sends a look. Null for a pose of no kept character.
fn cast_view(run: &Path, cell: &str) -> Value {
    let Some((name, c, poses)) = gp_mcp::layers::cast_of(run, cell) else {
        return Value::Null;
    };
    let theme = gp_mcp::layers::read(run)
        .map(|l| l.theme)
        .unwrap_or_default();
    json!({
        "name": name,
        "look": (!c.look.trim().is_empty()).then(|| c.look.trim().to_owned()),
        "ground": if c.ground.trim().is_empty() { gp_mcp::layers::GROUNDS[0].0 } else { c.ground.trim() },
        "grounds": gp_mcp::layers::GROUNDS.map(|g| g.0),
        "look_sheet": theme.look_sheet,
        "look_sheet_form": if theme.look_sheet_form.is_empty() { "figure" } else { theme.look_sheet_form.as_str() },
        "poses": poses.iter().map(|p| json!({
            "cell": p,
            "picture": picked_picture(run, p).is_some(),
            "approved": gp_mcp::pose::read(run, p).is_some_and(|r| r.approved),
        })).collect::<Vec<_>>(),
    })
}

/// A reference picture a pose's call sends, by its tag (owner
/// 2026-11-29: the prompt names a character reference; show it): @orig the
/// original, @outline its silhouette, and each TAG=FILE the run's last
/// enhance run gave (--face, --character, --shape).
fn pose_ref(run: &Path, cell: &str, tag: &str) -> Option<Vec<u8>> {
    let safe = gp_mcp::pose::safe(cell);
    match tag {
        "orig" => pose_thumb(run, cell),
        "outline" => fs::read(run.join("pieces").join(format!("{safe}.outline.png"))).ok(),
        t if t.starts_with("pose_") => pose_thumb(run, &t["pose_".len()..]),
        "look" => pose_settings(run, cell)
            .look
            .and_then(|l| picked_picture(run, &l))
            .map(|f| crate::theme_hint::look_sent(run, cell, f))
            .and_then(|f| fs::read(f).ok()),
        "face" => pose_settings(run, cell)
            .face
            .and_then(|f| face_file(run, &f))
            .and_then(|f| fs::read(f).ok()),
        "own" => gp_mcp::pose::own_picture(run, cell).and_then(|f| fs::read(f).ok()),
        _ => {
            let a = enhance_args(run).ok()?;
            a.face
                .iter()
                .chain(&a.character)
                .chain(&a.shape)
                .chain(&a.with)
                .find_map(|kv| kv.split_once('=').filter(|(t, _)| *t == tag))
                .and_then(|(_, f)| fs::read(f).ok())
        }
    }
}

/// The poses this server is making now, by run folder and cell.
static MAKING: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

/// How many poses this server is making now: gp serve doesn't move onto a
/// newly published gp while one is (serve/reload.rs), since the move ends
/// the call's thread with its task at the image service paid for and its
/// picture never downloaded.
pub(crate) fn making_count() -> usize {
    MAKING.lock().map_or(0, |m| m.len())
}

pub(crate) fn making_set(run: &Path, cell: &str, on: bool) {
    if let Ok(mut m) = MAKING.lock() {
        m.retain(|(r, c)| !(r == run && c == cell));
        if on {
            m.push((run.to_owned(), cell.to_owned()));
        }
    }
}

pub(super) fn making_now(run: &Path, cell: &str) -> bool {
    MAKING
        .lock()
        .is_ok_and(|m| m.iter().any(|(r, c)| r == run && c == cell))
}

/// The colour bank a pose is fitted under, or none for a plain fit. This
/// one function decides it for APPROVE and for the fit `gp theme pose
/// make` prints, so both fit a pose the same way.
///
/// The theme may draw a pose's character in one bank (`pic NAME@N` for
/// the cell's first game picture): the fit goes into that bank, so one
/// character of several drawn with the same codes keeps its own pictures
/// (owner 2026-11-29: the cowboy's approved poses went under the plain
/// names, drawn for the other guests, and his own bank-3 pictures stayed
/// old).
///
/// The board says first (row approve-bank-from-the-board: a mistaken bank-3
/// approval left the bartender's NAME@3 lines, and every later APPROVE
/// fitted him under them): `banks` is each sprite picture's colour banks
/// as the game showed them ([`board_banks`]). A picture shown in one bank
/// is one figure's, fitted plain for every bank. With no word from the
/// board on the picture, the theme's line alone, as before.
///
/// A picture shown in several banks is drawn for more than this figure,
/// and a plain fit of it would replace them all (GitHub issue 137: seven
/// poses of a new guest fitted plain broke a later room's pictures). Its
/// bank is, in this order: the character's own ([`pose_bank_for`]'s
/// `said`, kept by `gp theme pose make --bank K`), the theme's `pic
/// NAME@K` line, or the bank another pose of the same character is
/// fitted under by the theme's record. A pose the record says is fitted
/// plain already stays plain. Any other is refused, with the banks the
/// board shows and how to say one.
pub(crate) fn pose_bank(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: Option<&BTreeMap<String, BTreeSet<u8>>>,
) -> Result<Option<u8>, String> {
    let character = pose_character(run, cell);
    let said =
        gp_mcp::layers::read(run).and_then(|l| l.characters.get(&character).and_then(|c| c.bank));
    pose_bank_for(run, theme, cell, banks, &character, said)
}

/// The character a pose's record says it draws, or no name.
fn pose_character(run: &Path, cell: &str) -> String {
    gp_mcp::pose::read(run, cell)
        .map(|r| match r.layers {
            Some(p) if !p.character.is_empty() => p.character,
            _ => r.character,
        })
        .unwrap_or_default()
}

/// The cells of the run's sheets, in their order.
fn sheet_cells(run: &Path) -> Vec<String> {
    gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .filter_map(|c| c["cell"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// [`pose_bank`] for a pose of `character` whose bank is `said`: the
/// words a call is about to keep, which the run folder doesn't hold yet
/// (`gp theme pose make --dry-run`).
pub(crate) fn pose_bank_for(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: Option<&BTreeMap<String, BTreeSet<u8>>>,
    character: &str,
    said: Option<u8>,
) -> Result<Option<u8>, String> {
    // The pose's own figure decides, its first picture (the body; the
    // cowboy's sprite-customer-1a): a part it shares with a figure drawn in
    // another bank (the bartender's tap and legs, owner 2026-11-29: his
    // pour got a second, garbled bank-3 set on the get-ready screen) doesn't.
    let Some(n) = pose_pictures(run, cell).into_iter().next() else {
        return Ok(None);
    };
    // A cell of one colour bank (its figure's picture is `NAME@K`, a cell
    // of the sheets for each bank the board shows the code in) says its
    // bank itself: its fit writes `pic NAME@K` with no bank given, and a
    // character's other bank contradicts it.
    if let Some((base, own)) = gp_look::board::split_banked(&n) {
        return match said {
            Some(k) if k != own => Err(format!(
                "{cell} is the figure the game draws with {base} in colour bank {own}, and {}'s colour bank is {k}: a character is one bank's cells. `gp theme pose banks GAME THEME` lists each bank's cells",
                if character.is_empty() {
                    "the character"
                } else {
                    character
                }
            )),
            _ => Ok(None),
        };
    }
    let shown = banks.and_then(|b| b.get(&n));
    let list = |k: &BTreeSet<u8>| k.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    // A bank the board never shows the figure in is no bank of his: a fit
    // under it is drawn nowhere, and the next plain fit puts the picture
    // where the game does draw it (GitHub issue 145: AD05's c2, drawn in
    // bank 1 only, made as a bank-3 character's).
    if let (Some(k), Some(s)) = (said, shown)
        && !s.is_empty()
        && !s.contains(&k)
    {
        return Err(format!(
            "{}'s colour bank is {k}, and the board shows {n} in bank{} {} only: this pose is not his. Make it as the character of bank {}",
            if character.is_empty() {
                "the character"
            } else {
                character
            },
            if s.len() == 1 { "" } else { "s" },
            list(s),
            list(s)
        ));
    }
    if shown.is_some_and(|k| k.len() <= 1) {
        return Ok(None);
    }
    if let Some(k) = said {
        return match shown {
            Some(s) if !s.contains(&k) => Err(format!(
                "{character}'s colour bank is {k}, and the board shows {n} in banks {} only. Say the bank the game draws him in",
                list(s)
            )),
            _ => Ok(Some(k)),
        };
    }
    let dir = art_dir(theme);
    let art = fs::read_to_string(dir.join("art.txt")).unwrap_or_default();
    let line = art.lines().find_map(|l| {
        let w = l.strip_prefix("pic ")?.split_whitespace().next()?;
        let (base, bank) = w.split_once('@')?;
        let bank: u8 = bank.parse().ok()?;
        (base == n && shown.is_none_or(|k| k.contains(&bank))).then_some(bank)
    });
    let Some(shown) = shown else {
        return Ok(line);
    };
    if line.is_some() {
        return Ok(line);
    }
    // The theme's record of its fits: the game pictures each cell gave.
    let made =
        crate::theme_build::side_text(dir, crate::theme_fit_large::MADE_FROM).unwrap_or_default();
    let gave = |c: &str| -> Vec<&str> {
        made.lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .filter(|w| w.first() == Some(&"cell") && w.get(2) == Some(&c))
            .flat_map(|w| w.into_iter().skip(3))
            .collect()
    };
    // Another pose of the same character, fitted under a bank.
    if !character.is_empty() {
        for other in sheet_cells(run) {
            if other == cell || pose_character(run, &other) != character {
                continue;
            }
            let Some(m) = pose_pictures(run, &other).into_iter().next() else {
                continue;
            };
            let k = gave(&other).into_iter().find_map(|name| {
                let (base, k) = name.split_once('@')?;
                (base == m).then(|| k.parse::<u8>().ok()).flatten()
            });
            if let Some(k) = k.filter(|k| shown.contains(k)) {
                return Ok(Some(k));
            }
        }
    }
    // A pose fitted plain before this rule stays as it is.
    if gave(cell).contains(&n.as_str()) {
        return Ok(None);
    }
    let whose = if character.is_empty() {
        "this figure's".to_owned()
    } else {
        format!("{character}'s")
    };
    Err(format!(
        "the board shows {n} in colour banks {}, so the game draws more than this figure with its codes, and a plain fit would put the new picture in every one. Nothing says which bank is {whose}: the theme has no `pic {n}@K` line and no other pose of the character is fitted under a bank. Say it with `gp theme pose make GAME THEME --character NAME --bank K ...`, which keeps it for the character, or fit this one pose with `gp theme fit GAMEPATH --sheets RUN/sheets --large -o THEME --only {cell} --bank K`, and the character's other poses take its bank",
        list(shown)
    ))
}

/// Where APPROVE fits a pose of `theme`, and the board's word on colour
/// banks: the folder of the theme the page shows (none when the screen
/// offers no theme of that id, and the fit goes into the theme the run
/// names), and each sprite picture's banks from the sheet `gp theme look
/// sheet` wrote for the game (row approve-bank-from-the-board).
pub(crate) fn approve_target(
    paths: &Paths,
    game: &str,
    theme: &str,
) -> (Option<PathBuf>, Option<BTreeMap<String, BTreeSet<u8>>>) {
    let into = super::live::own_themes(paths, game)
        .into_iter()
        .find(|(id, _)| id == theme)
        .and_then(|(_, d)| d.parent().map(Path::to_path_buf));
    let banks = board_banks(&crate::theme_board::sheet_dir(&paths.home, game));
    (into, banks)
}

/// The folder of a theme's art.txt: THEME/theme, or THEME itself.
fn art_dir(theme: &Path) -> PathBuf {
    let t = theme.join("theme");
    if t.join("art.txt").is_file() {
        t
    } else {
        theme.to_owned()
    }
}

/// Whether a cell of the run's sheets is a part of its picture (its
/// `only` boxes, written by `gp theme pose part`).
pub(crate) fn is_part(run: &Path, cell: &str) -> bool {
    gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .any(|c| {
                    c["cell"].as_str() == Some(cell)
                        && c["only"].as_array().is_some_and(|b| !b.is_empty())
                })
        })
}

/// A pose's game pictures, as the run's sheets name them: its figure's
/// parts (the first its body), then its grid's pictures.
fn pose_pictures(run: &Path, cell: &str) -> Vec<String> {
    let Some(sheets) =
        gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Vec::new();
    };
    let Some(c) = sheets["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten())
        .find(|c| c["cell"].as_str() == Some(cell))
    else {
        return Vec::new();
    };
    let mut names: Vec<String> = c["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["picture"].as_str().map(str::to_owned))
        .collect();
    for row in c["pictures"].as_array().into_iter().flatten() {
        for n in row.as_array().into_iter().flatten() {
            if let Some(n) = n.as_str() {
                names.push(n.to_owned());
            }
        }
    }
    names
}

/// The colour banks the game showed each sprite picture in, from `gp theme
/// look sheet`'s names.toml in `sheet`: its `[banks]` table, and any
/// `NAME@K` it counted. None when it says nothing of banks (a sheet made
/// before either).
fn board_banks(sheet: &Path) -> Option<BTreeMap<String, BTreeSet<u8>>> {
    let t: toml::Table = fs::read_to_string(sheet.join(crate::theme_board::SEEN_FILE))
        .ok()?
        .parse()
        .ok()?;
    let mut out: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for (n, v) in t
        .get("banks")
        .and_then(|b| b.as_table())
        .into_iter()
        .flatten()
    {
        for k in v.as_array().into_iter().flatten() {
            if let Some(k) = k.as_integer().and_then(|k| u8::try_from(k).ok()) {
                out.entry(n.clone()).or_default().insert(k);
            }
        }
    }
    for n in t
        .get("seen")
        .and_then(|s| s.as_table())
        .into_iter()
        .flatten()
        .map(|(n, _)| n)
    {
        if let Some((base, k)) = n.split_once('@')
            && let Ok(k) = k.parse()
        {
            out.entry(base.to_owned()).or_default().insert(k);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// After a plain fit, the banked pictures it no longer writes: each
/// `NAME@K` of the pose's pictures the board shows in one bank only, its
/// `pic` and `also` lines in art.txt, its file where no other line names
/// it, and its names in made-from.txt (row approve-bank-from-the-board).
/// The names dropped.
pub(crate) fn drop_stale_banks(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: &BTreeMap<String, BTreeSet<u8>>,
) -> Result<Vec<String>, String> {
    let dir = art_dir(theme);
    let art_path = dir.join("art.txt");
    let Ok(art) = fs::read_to_string(&art_path) else {
        return Ok(Vec::new());
    };
    let plain: BTreeSet<String> = pose_pictures(run, cell)
        .into_iter()
        .filter(|n| banks.get(n).is_some_and(|k| k.len() <= 1))
        .collect();
    let stale = |w: &str| {
        w.split_once('@')
            .is_some_and(|(base, k)| plain.contains(base) && k.parse::<u8>().is_ok())
    };
    let mut dropped: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut text = String::new();
    for l in art.lines() {
        let t = l.trim_start();
        let words: Vec<&str> = t.split_whitespace().collect();
        if matches!(words.first(), Some(&("pic" | "also")))
            && words.get(1).is_some_and(|w| stale(w))
        {
            if words[0] == "pic" {
                dropped.push(words[1].to_owned());
                if let Some(f) = words.get(2) {
                    files.push((*f).to_owned());
                }
            }
            continue;
        }
        text.push_str(l);
        text.push('\n');
    }
    if dropped.is_empty() {
        return Ok(dropped);
    }
    fs::write(&art_path, &text).map_err(|e| format!("{}: {e}", art_path.display()))?;
    for f in files {
        if !text.split_whitespace().any(|w| w == f) {
            let _ = fs::remove_file(dir.join(&f));
        }
    }
    let rec = dir.join(crate::theme_fit_large::MADE_FROM);
    if let Ok(t) = crate::theme_build::side_text(dir, crate::theme_fit_large::MADE_FROM) {
        let mut out = String::new();
        for l in t.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let at = match w.first() {
                Some(&"cell") => 3,
                Some(&"picture" | &"fit") => 2,
                Some(&"placed" | &"hand") => 1,
                _ => {
                    out.push_str(l);
                    out.push('\n');
                    continue;
                }
            };
            let rest: Vec<&str> = w
                .iter()
                .skip(at)
                .copied()
                .filter(|n| !dropped.iter().any(|d| d == n))
                .collect();
            if !rest.is_empty() {
                out.push_str(&format!(
                    "{} {}\n",
                    w[..at.min(w.len())].join(" "),
                    rest.join(" ")
                ));
            }
        }
        fs::write(&rec, out).map_err(|e| format!("{}: {e}", rec.display()))?;
    }
    Ok(dropped)
}

/// A theme's source folder, where its element records are: `THEME-src` in
/// the game's `themes` folder of the games checkout, else `THEME-src`
/// beside the folder of the theme the page shows (`theme_dir`, the folder
/// of its art.txt). None when neither is there.
fn theme_src(game: &str, theme: &str, theme_dir: Option<&Path>) -> Option<PathBuf> {
    let name = format!("{theme}-src");
    if !super::name_ok(theme) {
        return None;
    }
    let repo = crate::theme_template::games_root()
        .filter(|_| super::name_ok(game))
        .map(|r| r.join(game).join("themes").join(&name));
    let beside = theme_dir.and_then(|d| {
        let folder = if d.ends_with("theme") { d.parent()? } else { d };
        Some(folder.parent()?.join(&name))
    });
    [repo, beside].into_iter().flatten().find(|p| p.is_dir())
}

/// The game pictures this pose shares with other poses, each with the pose
/// that owns it (the first in the sheets, the only pose whose APPROVE draws
/// it), whether the owner is approved yet, and every pose drawing it (row
/// shared-picture-has-one-pose).
fn pose_shared(run: &Path, cell: &str) -> Vec<Value> {
    let Ok(m) = crate::theme_sheet::Manifest::load(&run.join("sheets")) else {
        return Vec::new();
    };
    let cells: Vec<_> = m.sheets.iter().flat_map(|s| &s.cells).collect();
    crate::theme_fit_large::picture_owners(&cells)
        .into_iter()
        .filter(|(_, v)| v.iter().any(|c| c == cell))
        .map(|(picture, poses)| {
            let owner = poses[0].clone();
            json!({
                "picture": picture,
                "owner": owner,
                "owner_approved": gp_mcp::pose::approved(run, &owner),
                "poses": poses,
            })
        })
        .collect()
}

/// `poses/CELL.refs.json`: the other poses whose originals the pose's
/// calls send as references (`@pose_R01`).
fn pose_refs_path(run: &Path, cell: &str) -> PathBuf {
    gp_mcp::pose::refs_path(run, cell)
}

/// The pose's references as kept (`poses/CELL.refs.json`), a table; the
/// first form, a bare list of poses, is its `poses`.
fn pose_refs_stored(run: &Path, cell: &str) -> serde_json::Map<String, Value> {
    match fs::read_to_string(pose_refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        Some(Value::Object(m)) => m,
        Some(Value::Array(a)) => [("poses".to_owned(), Value::Array(a))]
            .into_iter()
            .collect(),
        _ => serde_json::Map::new(),
    }
}

/// One change to a pose's references (`POST api/poses/CELL/refs`). Only
/// the fields the body names change; every other is left as kept, so a
/// page opened before another change can't put back what that change took
/// off (GitHub issue 91: a look cleared on a pose was set again by a page
/// still open from before, which sent it with another change).
///
/// - `outline`, `run_refs`: true or false.
/// - `look`: a pose with a picked result, or null to take it off (kept as
///   `false`, so a character's look anchor doesn't come back in its place).
/// - `hint`: the form of the hint sheet this pose's `@look` is, `figure`,
///   `head` or `colours`, in place of its character's and the theme's; or
///   null for theirs.
/// - `face`: a PNG in the run's `refs` folder, or null.
/// - `own`: true to send the pose's own picked picture as `@own` (a look
///   anchor can't name itself as `@look`; GitHub issue 110), false to stop.
/// - `add_pose`, `remove_pose`: one other pose's original (`@pose_CELL`);
///   `poses`: the whole list.
/// - `remove_extra`: one extra picture by its tag; `extra`: the whole list.
/// - `sentence: true`: each sentence of the pose's kept words that names a
///   reference this call takes off goes too
///   ([`gp_mcp::pose::remove_tag_sentences`]).
///
/// What it says besides the pose: `removed_sentences`, or `sentence_kept`
/// with why none could be taken out.
pub(crate) fn pose_refs_change(run: &Path, cell: &str, v: &Value) -> Result<Value, String> {
    let mut kept = pose_refs_stored(run, cell);
    let names = |x: &Value| -> Vec<String> {
        x.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect()
    };
    let pose_ok = |p: &str| p != cell && pose_thumb(run, p).is_some();
    // The tags this call takes off, for their sentences.
    let mut off: Vec<String> = Vec::new();
    let mut poses = names(kept.get("poses").unwrap_or(&Value::Null));
    if v["poses"].is_array() {
        let now: Vec<String> = names(&v["poses"])
            .into_iter()
            .filter(|p| pose_ok(p))
            .collect();
        off.extend(
            poses
                .iter()
                .filter(|p| !now.contains(p))
                .map(|p| format!("pose_{p}")),
        );
        poses = now;
    }
    if let Some(p) = v["add_pose"].as_str()
        && pose_ok(p)
        && !poses.iter().any(|x| x == p)
    {
        poses.push(p.to_owned());
    }
    if let Some(p) = v["remove_pose"].as_str() {
        poses.retain(|x| x != p);
        off.push(format!("pose_{p}"));
    }
    kept.insert("poses".into(), json!(poses));
    if let Some(on) = v["outline"].as_bool() {
        kept.insert("outline".into(), json!(on));
        if !on {
            off.push("outline".into());
        }
    }
    if let Some(on) = v["run_refs"].as_bool() {
        kept.insert("run_refs".into(), json!(on));
        if !on && let Ok(a) = enhance_args(run) {
            off.extend(
                a.face
                    .iter()
                    .chain(&a.character)
                    .chain(&a.shape)
                    .chain(&a.with)
                    .filter_map(|kv| kv.split_once('=').map(|(t, _)| t.to_owned())),
            );
        }
    }
    if v.get("look").is_some() {
        match v["look"]
            .as_str()
            .filter(|l| *l != cell && picked_picture(run, l).is_some())
        {
            Some(l) => kept.insert("look".into(), json!(l)),
            None => {
                off.push("look".into());
                kept.insert("look".into(), json!(false))
            }
        };
    }
    if v.get("hint").is_some() {
        match v["hint"]
            .as_str()
            .filter(|h| gp_mcp::pose::HINT_FORMS.contains(h))
        {
            Some(h) => kept.insert("hint".into(), json!(h)),
            None => kept.remove("hint"),
        };
    }
    if v.get("face").is_some() {
        let face = v["face"].as_str().filter(|f| face_file(run, f).is_some());
        if face.is_none() {
            off.push("face".into());
        }
        kept.insert("face".into(), json!(face));
    }
    if let Some(on) = v["own"].as_bool() {
        kept.insert("own".into(), json!(on));
        if !on {
            off.push("own".into());
        }
    }
    let mut extra = names(kept.get("extra").unwrap_or(&Value::Null));
    let tag_of = |e: &str| e.split_once('=').map_or(e, |x| x.0).to_owned();
    if v["extra"].is_array() {
        let now: Vec<String> = names(&v["extra"])
            .into_iter()
            .filter(|p| extra_file(run, p).is_some())
            .collect();
        off.extend(extra.iter().filter(|e| !now.contains(e)).map(|e| tag_of(e)));
        extra = now;
    }
    if let Some(t) = v["remove_extra"].as_str() {
        extra.retain(|e| tag_of(e) != t);
        off.push(t.to_owned());
    }
    kept.insert("extra".into(), json!(extra));
    let f = pose_refs_path(run, cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&f, Value::Object(kept).to_string()).map_err(|e| format!("{}: {e}", f.display()))?;
    if v["sentence"] != true || off.is_empty() {
        return Ok(json!({}));
    }
    Ok(match gp_mcp::pose::remove_tag_sentences(run, cell, &off) {
        Ok(gone) => json!({"removed_sentences": gone}),
        Err(e) => json!({"sentence_kept": e}),
    })
}

/// The PNGs in the run's `refs` folder, by name: the pictures a pose can
/// send as its face.
fn ref_files(run: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(run.join("refs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| face_file(run, n).is_some())
        .collect();
    out.sort();
    out
}

/// A pose's figure as the run's sheets list it: its parts (each `picture`,
/// its `at` in the figure in game pixels, and `flip` where the board draws
/// it flipped) and a part's size, the board's sprite. Null parts for a
/// pose of one picture or none.
pub(crate) fn pose_parts(run: &Path, cell: &str) -> (Value, Value) {
    let parts =
        gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|sheets| {
                sheets["sheets"]
                    .as_array()?
                    .iter()
                    .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                    .find(|c| c["cell"].as_str() == Some(cell))
                    .map(|c| c["parts"].clone())
            })
            .filter(|p| p.as_array().is_some_and(|a| !a.is_empty()))
            .unwrap_or(Value::Null);
    (parts, json!(gp_look::board::SPRITE_SIZE))
}

/// A pose's own references (owner 2026-11-29: the references sent should
/// be individualized per pose): whether its @outline goes, whether the
/// run's own pictures (--face, --character, --shape, --ref) go, and the
/// other poses whose originals go. Unset, the outline follows the run and
/// the run's pictures stay home.
#[derive(Default)]
struct PoseRefs {
    poses: Vec<String>,
    outline: Option<bool>,
    run_refs: bool,
    /// Another pose whose picked result goes as `@look`, for one rendering
    /// and lighting across a character's poses (owner 2026-11-29: the
    /// cowboy's poses had inconsistent lighting).
    look: Option<String>,
    /// A picture of the character's face kept in the run's `refs` folder
    /// (its file name), sent as `@face` (owner 2026-11-30: a close-up of
    /// the bartender, made with only his small whole-figure pose as
    /// `@look`, "doesn't look like the other sprites").
    face: Option<String>,
    /// Other pictures of the run's own sent with this pose's calls, each
    /// `TAG=NAME.png` from the run's `refs` folder, as `@TAG` (owner
    /// 2026-11-30: four rounds of a hand described in words never held a
    /// can the model was not shown; "ok try that approach", of sending the
    /// frame's own close look at the hand on the can).
    extra: Vec<String>,
    /// Whether the pose's own picked picture goes as `@own`: what a look
    /// anchor, which can't name itself as `@look`, holds its style with
    /// when it is made again (GitHub issue 110).
    own: bool,
}

fn pose_settings(run: &Path, cell: &str) -> PoseRefs {
    let v: Value = fs::read_to_string(pose_refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let list = |x: &Value| -> Vec<String> {
        x.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect()
    };
    let mut out = if v.is_array() {
        PoseRefs {
            poses: list(&v),
            ..PoseRefs::default()
        }
    } else {
        PoseRefs {
            poses: list(&v["poses"]),
            outline: v["outline"].as_bool(),
            run_refs: v["run_refs"].as_bool().unwrap_or(false),
            look: v["look"].as_str().map(str::to_owned),
            face: v["face"].as_str().map(str::to_owned),
            extra: list(&v["extra"]),
            own: v["own"] == true,
        }
    };
    // A look taken off this pose (`false`) stays off, its character's
    // anchor or not: a look removed in the editor came back. A character's
    // pose sends its character's look anchor and outline choice where it
    // sets none of its own (character-description-in-every-pose).
    out.look = gp_mcp::pose::look_of(run, cell);
    if let Some(c) = gp_mcp::pose::character_of(run, cell) {
        out.outline = out.outline.or(c.outline);
    }
    out
}

/// A pose's picked result (its record's picked candidate, else its last).
/// A face picture of the run's own: `RUN/refs/NAME`, a PNG's plain file
/// name (no folder in it), when the file is there.
fn face_file(run: &Path, name: &str) -> Option<PathBuf> {
    let plain = !name.is_empty()
        && name.ends_with(".png")
        && !name.contains(['/', '\\'])
        && !name.starts_with('.');
    let f = run.join("refs").join(name);
    (plain && f.is_file()).then_some(f)
}

/// A pose's extra picture `TAG=NAME.png`: its tag (lower-case letters, and
/// none of the tags the editor sends itself) and its file in the run's
/// `refs` folder, when both are sound.
fn extra_file(run: &Path, setting: &str) -> Option<(String, PathBuf)> {
    let (tag, name) = setting.split_once('=')?;
    let word = !tag.is_empty()
        && tag.chars().all(|c| c.is_ascii_lowercase())
        && !["orig", "outline", "look", "face", "own"].contains(&tag);
    let f = face_file(run, name)?;
    word.then(|| (tag.to_owned(), f))
}

pub(crate) fn picked_picture(run: &Path, cell: &str) -> Option<PathBuf> {
    let sha = gp_mcp::pose::read(run, cell)
        .map(|r| r.picked)
        .filter(|p| !p.is_empty())
        .or_else(|| gp_mcp::pose::candidates(run, cell).pop().map(|c| c.sha256))?;
    let f = gp_mcp::pose::picture(run, cell, &sha);
    f.is_file().then_some(f)
}

fn pose_refs(run: &Path, cell: &str) -> Vec<String> {
    pose_settings(run, cell).poses
}

/// A pose as the theme draws it now (owner 2026-11-29: the editor shows
/// the new sprites, not only the old): the cell's parts (`sheets.json`,
/// each game picture at its place in game pixels) drawn from the theme's
/// own pictures (`art.txt` `pic` lines, at its `scale`), a colour bank's
/// picture (`NAME@N`) where the theme has no plain one. None when the
/// theme draws none of its parts.
fn pose_now(run: &Path, theme_dir: &Path, cell: &str) -> Option<Vec<u8>> {
    use gp_theme::pix::Rgba;
    let art = fs::read_to_string(theme_dir.join("art.txt")).ok()?;
    let mut scale = 1u32;
    let mut pics: std::collections::HashMap<String, (String, i64, i64)> =
        std::collections::HashMap::new();
    for l in art.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            ["scale", k, ..] => scale = k.parse().unwrap_or(1).max(1),
            ["pic", name, file, _, _, dx, dy, ..] => {
                pics.insert(
                    (*name).to_owned(),
                    (
                        (*file).to_owned(),
                        dx.parse().unwrap_or(0),
                        dy.parse().unwrap_or(0),
                    ),
                );
            }
            _ => {}
        }
    }
    let sheets: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()?,
    )
    .ok()?;
    let c = sheets["sheets"]
        .as_array()?
        .iter()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten())
        .find(|c| c["cell"].as_str() == Some(cell))?;
    let size: Vec<u32> = c["size"]
        .as_array()?
        .iter()
        .filter_map(|n| n.as_u64().map(|n| n as u32))
        .collect();
    let [w, h] = size[..] else { return None };
    let mut out = Rgba::new(w * scale, h * scale);
    let mut drew = false;
    // A cell drawn from one game picture names it under "pictures", with no
    // parts: that picture at the cell's top left.
    let one: Vec<Value> = c["pictures"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .map(|n| vec![json!({"picture": n, "at": [0, 0]})])
        .unwrap_or_default();
    let parts: Vec<Value> = match c["parts"].as_array() {
        Some(a) if !a.is_empty() => a.clone(),
        _ => one,
    };
    for p in &parts {
        let Some(name) = p["picture"].as_str() else {
            continue;
        };
        let found = pics
            .get(name)
            .or_else(|| (0..4).find_map(|b| pics.get(&format!("{name}@{b}"))));
        let Some((file, dx, dy)) = found else {
            continue;
        };
        let Ok(img) = Rgba::load(&theme_dir.join(file)) else {
            continue;
        };
        let at = |k: &str| p["at"][if k == "x" { 0 } else { 1 }].as_i64().unwrap_or(0);
        // A part the board draws flipped is drawn flipped in its sprite's
        // box (row figure-part-drawn-mirrored).
        let flip = p["flip"].as_bool().unwrap_or(false);
        let side = i64::from(gp_look::board::SPRITE_SIZE[0]);
        let x0 = if flip {
            side - dx - i64::from(img.width / scale.max(1))
        } else {
            *dx
        };
        let (ox, oy) = (
            (at("x") + x0) * i64::from(scale),
            (at("y") + dy) * i64::from(scale),
        );
        for y in 0..img.height {
            for x in 0..img.width {
                let px = img.get(if flip { img.width - 1 - x } else { x }, y);
                let (tx, ty) = (ox + i64::from(x), oy + i64::from(y));
                if px[3] >= 128
                    && tx >= 0
                    && ty >= 0
                    && (tx as u32) < out.width
                    && (ty as u32) < out.height
                {
                    out.set(tx as u32, ty as u32, px);
                }
            }
        }
        drew = true;
    }
    drew.then(|| out.png())
}

/// A pose's picture for the editor's lists (owner 2026-11-29: a sprite
/// editor shows its sprites as pictures): the original kept at 4x
/// (`poses/CELL/original.png`), else the piece an enhance run cut for it
/// (`RUN/pieces/CELL.png`), else the cell's own place on its sheet
/// (`RUN/sheets/sheets.json`'s rect on the sheet's image).
pub(crate) fn pose_thumb(run: &Path, cell: &str) -> Option<Vec<u8>> {
    let safe = gp_mcp::pose::safe(cell);
    for f in [
        gp_mcp::pose::original_path(run, cell),
        run.join("pieces").join(format!("{safe}.png")),
    ] {
        if let Ok(b) = fs::read(&f) {
            return Some(b);
        }
    }
    let sheets: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()?,
    )
    .ok()?;
    for s in sheets["sheets"].as_array()? {
        for c in s["cells"].as_array().into_iter().flatten() {
            if c["cell"].as_str() != Some(cell) {
                continue;
            }
            let r: Vec<u32> = c["rect"]
                .as_array()?
                .iter()
                .filter_map(|n| n.as_u64().map(|n| n as u32))
                .collect();
            let [x, y, w, h] = r[..] else { return None };
            let img =
                gp_theme::pix::Rgba::load(&run.join("sheets").join(s["image"].as_str()?)).ok()?;
            let mut out = gp_theme::pix::Rgba::new(w, h);
            for j in 0..h.min(img.height.saturating_sub(y)) {
                for i in 0..w.min(img.width.saturating_sub(x)) {
                    out.set(i, j, img.get(x + i, y + j));
                }
            }
            return Some(out.png());
        }
    }
    None
}

/// What makes a pose's original with no call, in a colour bank or in
/// none: gp theme generate's [`crate::theme_generate::keep_original`],
/// but in the tests, which have no ROM to cut a piece from.
pub(crate) type Keeper = Arc<dyn Fn(&Path, &str, Option<u8>) -> Result<(), String> + Send + Sync>;

/// The tests' keepers, by run folder.
#[cfg(test)]
static ORIGINAL_KEEPERS: Mutex<Vec<(PathBuf, Keeper)>> = Mutex::new(Vec::new());

fn original_keeper(run: &Path) -> Keeper {
    #[cfg(test)]
    if let Some((_, k)) = ORIGINAL_KEEPERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, _)| r == run)
    {
        return k.clone();
    }
    let _ = run;
    Arc::new(crate::theme_generate::keep_original)
}

/// What makes the originals of `run`'s poses in a test.
#[cfg(test)]
pub(crate) fn keeper_in_test(run: &Path, keeper: Keeper) {
    let mut all = ORIGINAL_KEEPERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(r, _)| r != run);
    all.push((run.to_owned(), keeper));
}

/// What a pose's colour bank is decided from: the theme folder APPROVE
/// fits it into, and the banks the board shows each sprite picture in.
pub(crate) struct BankCtx {
    pub theme: PathBuf,
    pub banks: Option<BTreeMap<String, BTreeSet<u8>>>,
}

/// [`BankCtx`] of a game's theme, read as APPROVE's route reads it
/// ([`approve_target`]): the theme the screen offers, else the theme the
/// run's enhance options name, else no theme's lines at all.
pub(crate) fn bank_ctx(paths: &Paths, game: &str, theme: &str, run: &Path) -> BankCtx {
    let (into, banks) = approve_target(paths, game, theme);
    BankCtx {
        theme: into
            .or_else(|| enhance_args(run).ok().and_then(|a| a.theme))
            .unwrap_or_else(|| run.to_owned()),
        banks,
    }
}

/// The colour bank a pose's piece is cut in: its original, its outline
/// and what its call sends (GitHub issue 137). It is the bank of its fit
/// ([`pose_bank`]), so a pose is one character from its original to its
/// `pic` line. None is the colours the game showed the picture in most,
/// as before: a picture of one bank, and every approved pose, whose kept
/// original and record stay as they are. An error is a pose of several
/// banks with none said: no call is made for it.
///
/// A cell of one colour bank (its figure's picture is `NAME@K`) is cut in
/// that bank, approved or not: `gp theme pose sheet --banks` marks it OWN
/// (GitHub issue 217: M01 and AF01 to AF05 had no column marked).
pub(crate) fn piece_bank(run: &Path, ctx: &BankCtx, cell: &str) -> Result<Option<u8>, String> {
    let own = pose_pictures(run, cell)
        .into_iter()
        .next()
        .and_then(|n| gp_look::board::split_banked(&n).map(|(_, k)| k));
    if gp_mcp::pose::approved(run, cell) {
        return Ok(own);
    }
    pose_bank(run, &ctx.theme, cell, ctx.banks.as_ref()).map(|b| b.or(own))
}

/// The banks the board shows a pose's first picture in, lowest first;
/// none when the board says nothing of it.
pub(crate) fn pose_banks_shown(run: &Path, ctx: &BankCtx, cell: &str) -> Vec<u8> {
    pose_pictures(run, cell)
        .first()
        .map(|n| gp_look::board::split_banked(n).map_or(n.as_str(), |(base, _)| base))
        .and_then(|n| ctx.banks.as_ref()?.get(n))
        .map(|k| k.iter().copied().collect())
        .unwrap_or_default()
}

/// What cuts a pose's piece in one colour bank for `gp theme pose sheet
/// --banks`: [`crate::theme_generate::cut_in_bank`], but in the tests.
pub(crate) type Cutter = Arc<dyn Fn(&Path, &str, u8, &Path) -> Result<(), String> + Send + Sync>;

#[cfg(test)]
static BANK_CUTTERS: Mutex<Vec<(PathBuf, Cutter)>> = Mutex::new(Vec::new());

/// What cuts the pieces of `run`'s poses in a test.
#[cfg(test)]
pub(crate) fn cutter_in_test(run: &Path, cutter: Cutter) {
    let mut all = BANK_CUTTERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(r, _)| r != run);
    all.push((run.to_owned(), cutter));
}

/// A pose's original in the colour bank `bank`, as a picture: cut now
/// into `RUN/pieces/CELL.bankK.png`, outside any repo, with no call. It
/// is no pose's kept original.
pub(crate) fn pose_in_bank(
    run: &Path,
    cell: &str,
    bank: u8,
) -> Result<gp_theme::pix::Rgba, String> {
    let out = run
        .join("pieces")
        .join(format!("{}.bank{bank}.png", gp_mcp::pose::safe(cell)));
    if let Some(d) = out.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    #[cfg(test)]
    let hook = BANK_CUTTERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, _)| r == run)
        .map(|(_, c)| c.clone());
    #[cfg(not(test))]
    let hook: Option<Cutter> = None;
    match hook {
        Some(cut) => cut(run, cell, bank, &out)?,
        None => crate::theme_generate::cut_in_bank(run, cell, Some(bank), &out)?,
    }
    gp_theme::pix::Rgba::load(&out).map_err(|e| format!("{}: {e}", out.display()))
}

/// How long a pose whose original could not be made is not tried again:
/// a list of hundreds of poses asks for each one's picture at once, and
/// with no ROM every try starts a process that fails.
const ORIGINAL_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// The originals being made, one at a time, and the poses whose original
/// could not be made, with why and when.
#[allow(clippy::type_complexity)]
static ORIGINALS: Mutex<Vec<(PathBuf, String, String, std::time::Instant)>> =
    Mutex::new(Vec::new());

/// Whether a kept original was cut in other colours than the pose's bank
/// `bank` and may be cut again: only a pose that is not approved and has
/// no candidate, since a candidate is compared with the original it was
/// made from. What cut it is the last line of `poses/CELL.origs.jsonl`.
fn original_stale(run: &Path, cell: &str, bank: Option<u8>) -> bool {
    let Some(k) = bank else {
        return false;
    };
    !gp_mcp::pose::approved(run, cell)
        && gp_mcp::pose::candidates(run, cell).is_empty()
        && crate::theme_pose_refs::read_made(run, cell)
            .last()
            .is_some_and(|m| !m.parts.iter().any(|p| p.contains(&format!("@{k}@"))))
}

/// A pose's original (`poses/CELL/original.png`), made now when the run
/// keeps none (GitHub issue 140): cut from the pose's cell of the sheets
/// by the code GENERATE uses and kept where GENERATE keeps it, with no
/// call and no line of the ledger. With `ctx` it is cut in the pose's
/// colour bank ([`piece_bank`]; a pose of several banks with none said
/// is cut in the colours the game showed it in most, so the page is not
/// empty), and one kept in other colours is cut again when no candidate
/// was made from it ([`original_stale`]). Any other kept original is
/// never made again. The error says in words why none can be made. The
/// pose editor's routes and `gp theme pose sheet` ask this one function.
/// `gp theme pose make --dry-run` does not, since it writes nothing.
pub(crate) fn pose_original(
    run: &Path,
    cell: &str,
    ctx: Option<&BankCtx>,
) -> Result<PathBuf, String> {
    let f = gp_mcp::pose::original_path(run, cell);
    let bank = ctx.and_then(|c| piece_bank(run, c, cell).ok().flatten());
    let kept = |f: &Path| f.is_file() && !original_stale(run, cell, bank);
    if kept(&f) {
        return Ok(f);
    }
    if cell.is_empty() || gp_mcp::pose::safe(cell) != cell {
        return Err(format!("{cell:?} is no pose's name"));
    }
    // One at a time: each is a process that draws the game.
    let mut failed = ORIGINALS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if kept(&f) {
        return Ok(f);
    }
    failed.retain(|(.., at)| at.elapsed() < ORIGINAL_RETRY);
    if let Some((_, _, why, _)) = failed.iter().find(|(r, c, ..)| r == run && c == cell) {
        // One kept in other colours is still an original to show.
        return if f.is_file() { Ok(f) } else { Err(why.clone()) };
    }
    // A pose being made keeps its original itself, in a moment.
    let made = if making_now(run, cell) {
        Err(format!(
            "{cell} is being made now, and that call keeps its original"
        ))
    } else {
        original_keeper(run)(run, cell, bank)
    };
    match made {
        Ok(()) if f.is_file() => Ok(f),
        Ok(()) => Err(format!("{cell}: no original was made")),
        Err(e) => {
            failed.push((
                run.to_owned(),
                cell.to_owned(),
                e.clone(),
                std::time::Instant::now(),
            ));
            if f.is_file() { Ok(f) } else { Err(e) }
        }
    }
}

/// [`pose_thumb`] with the pose's original made first when the run keeps
/// none, so the lists show the original's sprite for a pose never made
/// (GitHub issue 140). With no original to make, what [`pose_thumb`] has.
fn pose_thumb_made(run: &Path, cell: &str) -> Option<Vec<u8>> {
    if !gp_mcp::pose::original_path(run, cell).is_file() {
        let _ = pose_original(run, cell, None);
    }
    pose_thumb(run, cell)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `poses/CELL.making.json`: the pose editor's GENERATE for the pose, as
/// it goes (`making`) and as it ended (`done`, `failed` with why).
fn making_path(run: &Path, cell: &str) -> PathBuf {
    run.join("poses")
        .join(format!("{}.making.json", gp_mcp::pose::safe(cell)))
}

/// The options the run's last enhance run kept (`RUN/poses/enhance.json`).
pub(crate) fn enhance_args(run: &Path) -> Result<crate::theme_generate::GenerateArgs, String> {
    let f = crate::theme_generate::enhance_args_path(run);
    let t = fs::read_to_string(&f).map_err(|_| {
        format!(
            "{} isn't there: make a first round of this theme with gp theme generate --enhance --run {}",
            f.display(),
            run.display()
        )
    })?;
    serde_json::from_str(&t)
        .map(|a| crate::theme_generate::in_linked_folders(run, a))
        .map_err(|e| format!("{}: {e}", f.display()))
}

/// The model the run's own enhance calls go to (`poses/enhance.json`), or
/// "" for a run with no enhance options yet.
/// Why pose `cell` can't be made for its actor, or None: `said` names
/// the actor (the page's `"actor"`), else it is the actor whose pictures
/// hold the cell; a theme with no actors, or a cell no actor holds and
/// none said, refuses nothing. A cell that draws a sprite another actor
/// has is refused ([`crate::theme_pose_make::actor_problems`]).
fn pose_actor_refusal(run: &Path, cell: &str, said: Option<&str>) -> Option<String> {
    let actors = crate::theme_actor::actors_of_run(run);
    let a = match said {
        Some(n) => match actors.iter().find(|a| a.name == n) {
            Some(a) => a,
            None => return Some(format!("{cell}: the theme has no actor {n}")),
        },
        None => actors
            .iter()
            .find(|a| a.pictures.iter().any(|c| c == cell))?,
    };
    let spec: BTreeMap<String, crate::theme_pose_make::CellSpec> =
        [(cell.to_owned(), crate::theme_pose_make::CellSpec::default())].into();
    // A cell with no `[draws]` is held to an actor only when the page
    // names one: a theme's older records are not refused for it.
    let known = gp_mcp::pose::read(run, cell).is_some()
        && std::fs::read_to_string(gp_mcp::pose::record_path(run, cell))
            .ok()
            .and_then(|t| gp_theme_records::picture::read_pose_text(&t).ok())
            .is_some_and(|p| p.draws.is_some());
    if said.is_none() && !known {
        return None;
    }
    crate::theme_pose_make::actor_problems(run, &spec, a, &actors)
        .into_iter()
        .next()
}

/// The theme's actors on the pose workspace's rail (GitHub issue 169):
/// each pose line of `v` (GET api/poses) gets `actor`, the actor whose
/// pictures it is, and the list the actors with their poses and their
/// state, the ladder's ([`crate::theme_ladder::actor_state`]). Empty for a
/// theme with no actors.
fn pose_actors(run: &Path, v: &mut Value) -> Value {
    let actors = crate::theme_actor::actors_of_run(run);
    let mut out = Vec::new();
    for a in &actors {
        let mut poses: Vec<(bool, usize)> = Vec::new();
        let mut cells: Vec<String> = Vec::new();
        for p in v["poses"].as_array_mut().into_iter().flatten() {
            let cell = p["cell"].as_str().unwrap_or_default().to_owned();
            if !a.pictures.contains(&cell) || p.get("actor").is_some() {
                continue;
            }
            p["actor"] = json!(a.name);
            poses.push((
                p["approved"].as_bool().unwrap_or(false),
                p["candidates"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0),
            ));
            cells.push(cell);
        }
        if cells.is_empty() {
            continue;
        }
        out.push(json!({
            "name": a.name,
            "identity": a.identity,
            "like": a.like,
            "poses": cells,
            "state": crate::theme_ladder::actor_state(&poses),
        }));
    }
    json!(out)
}

fn run_model(run: &Path) -> String {
    enhance_args(run)
        .map(|a| a.enhance_model)
        .unwrap_or_default()
}

/// What GENERATE keeps for the pose: a whole prompt, or a character's pose
/// line (the character's name and the line).
enum Words {
    Prompt(String),
    PoseLine(String, String),
    /// A layered pose's GENERATE: its own parts where given, a whole
    /// prompt where the page sent one, and the layer whose draft is tried.
    Own {
        pose: Option<String>,
        extra: Option<String>,
        prompt: Option<String>,
        try_layer: Option<String>,
    },
}

/// The PROMPTS list of a run: its layers with who uses each, or `{"layers":
/// null}` for a run whose prompts are not in layers.
fn prompts_overview(run: &Path) -> Value {
    gp_mcp::layers::overview(run, &|c| pose_sent(run, c)).unwrap_or_else(|| json!({"layers": null}))
}

/// The pictures a pose's own references add to its call, each as the
/// TAG=FILE `gp theme generate --enhance` takes: its look (another pose's
/// picked picture), its face, its own picked picture as `@own` (sent from
/// where its candidate is kept, with no copy in the run's refs folder;
/// GitHub issue 110) and its extra pictures.
fn call_pictures(
    run: &Path,
    cell: &str,
    mine: &PoseRefs,
    a: &mut crate::theme_generate::GenerateArgs,
) {
    if let Some(f) = mine.look.as_deref().and_then(|l| picked_picture(run, l)) {
        // The look pose's picture, or its hint sheet when the theme asks
        // for one (GitHub issue 222).
        let f = crate::theme_hint::look_sent(run, cell, f);
        a.with.push(format!("look={}", f.display()));
    }
    if let Some(f) = mine.face.as_deref().and_then(|f| face_file(run, f)) {
        a.face.push(format!("face={}", f.display()));
    }
    if let Some(f) = gp_mcp::pose::own_picture(run, cell).filter(|_| mine.own) {
        a.with.push(format!("own={}", f.display()));
    }
    for (tag, f) in mine.extra.iter().filter_map(|e| extra_file(run, e)) {
        a.with.push(format!("{tag}={}", f.display()));
    }
}

/// The options of one pose's own call, as the pose editor's GENERATE makes
/// it: the run's last enhance run's (`poses/enhance.json`) for this cell
/// alone, with the pose's own references in place of the run's (`anchor`:
/// the pose is a look anchor to be made again; `try_layer`: a layer whose
/// draft the call composes with). It is the person's call, made again
/// (paid again), with no fit after it. The page's remake builds its calls
/// with it too, so both send the same thing.
fn pose_call_args(
    run: &Path,
    cell: &str,
    anchor: bool,
    try_layer: Option<String>,
) -> Result<crate::theme_generate::GenerateArgs, String> {
    // The one reference rule, held before anything is paid for (GitHub
    // issue 177).
    gp_mcp::pose::check_pose_reference_rule(run, cell, &pose_sent_set(run, cell, None))?;
    let mut a = enhance_args(run)?;
    a.person = true;
    // A look anchor the person said to make again ([`poses_route`]).
    a.anchor = anchor;
    a.try_layer = try_layer;
    a.only = vec![cell.to_owned()];
    let mine = pose_settings(run, cell);
    a.silhouette = mine.outline.unwrap_or(a.silhouette);
    if !mine.run_refs {
        a.face.clear();
        a.character.clear();
        a.shape.clear();
        a.with.clear();
    }
    call_pictures(run, cell, &mine, &mut a);
    for p in mine.poses {
        let f = run
            .join("poses")
            .join(gp_mcp::pose::safe(cell))
            .join(format!("ref-{}.png", gp_mcp::pose::safe(&p)));
        if let Some(d) = f.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Some(b) = pose_thumb(run, &p)
            && fs::write(&f, b).is_ok()
            && let Ok(img) = gp_theme::pix::Rgba::load(&f)
        {
            let k = (1024 / img.height.max(1)).max(1);
            let mut out = gp_theme::pix::Rgba::new(img.width * k, img.height * k);
            for y in 0..out.height {
                for x in 0..out.width {
                    out.set(x, y, img.get(x / k, y / k));
                }
            }
            if fs::write(&f, out.png()).is_ok() {
                a.with.push(format!("pose_{p}={}", f.display()));
            }
        }
    }
    a.again = true;
    a.yes = true;
    a.no_fit = true;
    // gp theme generate keeps the options it ran with as the run's
    // (poses/enhance.json); a pose's own references must not become every
    // pose's (owner 2026-11-29: the cowboy's B01 sent the bartender's R01
    // and R09), so this call leaves the run's as they are. They were put
    // back when the call ended, which let a GENERATE of another pose
    // started meanwhile read this pose's options as the run's and put
    // those back for good (GitHub issue 104).
    a.leave_args = true;
    Ok(a)
}

/// GENERATE: the pose's whole prompt kept in its record (refused when a
/// character's pose's prompt drops a shared line), then one call for it
/// alone (`anchor`: the pose is a look anchor and the person said to make
/// it again), made again (paid again) as the run's last enhance run made its
/// calls, in a thread of its own; its state in `making_path`.
fn pose_generate(
    paths: &Paths,
    run: &Path,
    cell: &str,
    words: &Words,
    models: &[String],
    anchor: bool,
    origin: &str,
) -> Result<(), String> {
    use gp_mcp::pose;
    if pose::approved(run, cell) {
        return Err(format!(
            "{cell} is approved, so locked: no new call is made for it"
        ));
    }
    let said = |v: Value| {
        let _ = fs::write(making_path(run, cell), v.to_string());
    };
    // A "making" marker this server isn't running was left by a gp serve
    // that restarted under its call: it is stale, and this GENERATE takes
    // its place (on 2026-12-01 such a marker refused every later GENERATE
    // of the pose until it was edited by hand: GitHub issue 85).
    if making_now(run, cell) {
        return Err(format!("{cell} is being made already"));
    }
    // Only in the move's last moment, when the server has looked at what
    // is at work and the exec is next (the same moment a yes waits): a
    // GENERATE started then would be cut off. While the server only waits
    // to move (a gate can keep it waiting for half an hour) a GENERATE
    // starts as ever, and the move waits for it in its turn. Refusing for
    // the whole wait locked the pose editor behind a running gate on
    // 2026-12-01, the day this check came in.
    if crate::serve::reload::sealed() {
        return Err(
            "gp serve is moving onto a newly published gp this moment: GENERATE again in a few seconds, so the call isn't cut off"
                .into(),
        );
    }
    let mut try_layer = None;
    // Whether the pose still composes from the layers after these words.
    let mut composed = false;
    match words {
        Words::Prompt(p) => {
            pose::set_prompt(run, cell, p)?;
        }
        Words::PoseLine(c, l) => {
            pose::set_pose_line(run, cell, c, l)?;
        }
        Words::Own {
            pose: sentence,
            extra,
            prompt,
            try_layer: t,
        } => {
            use gp_mcp::layers;
            composed = true;
            if sentence.is_some() || extra.is_some() {
                layers::set_own(
                    run,
                    cell,
                    &layers::Own {
                        pose: sentence.clone(),
                        extra: extra.clone(),
                        ..layers::Own::default()
                    },
                )?;
            } else if let Some(p) = prompt {
                // A whole prompt typed for a layered pose: the composed
                // words again change nothing; any other words become the
                // pose's own whole prompt (the person is never refused).
                let now = layers::prompt(run, cell, &pose_sent(run, cell))
                    .map(|c| c.text)
                    .unwrap_or_default();
                if layers::plain(p) != layers::plain(&now) {
                    if p.trim().is_empty() {
                        return Err(format!("{cell}: an empty prompt sends nothing to draw"));
                    }
                    layers::flatten(run, cell, p)?;
                    composed = false;
                }
            }
            if composed {
                try_layer.clone_from(t);
                // A draft that can't be tried on this pose is said before
                // anything is paid.
                if let Some(k) = t {
                    layers::prompt_trying(run, cell, &pose_sent(run, cell), k)?;
                }
            }
        }
    }
    // The words are the person's: kept as theirs, so no worker's call is
    // held to the character's approved prompt for them, and the call below
    // is theirs too (GitHub issue 91: the person may edit anything). A
    // pose composed from the layers has no whole prompt to mark.
    if !composed {
        pose::by_person(run, cell, &pose::same_character(&run.join("sheets"), cell))?;
    }
    let mut a = pose_call_args(run, cell, anchor, try_layer)?;
    a.origin = Some(origin.to_owned());
    said(json!({"state": "making", "at_ms": now_ms()}));
    let (paths, run, cell) = (paths.clone(), run.to_owned(), cell.to_owned());
    // One call for each model ticked (owner 2026-11-29: side by side with
    // different models), one after another, each its own candidate; none
    // ticked is the run's own model.
    let models: Vec<String> = if models.is_empty() {
        vec![a.enhance_model.clone()]
    } else {
        models.to_vec()
    };
    making_set(&run, &cell, true);
    // gp theme generate's run; a stand-in in a test, which has no ROM.
    let maker = remake_maker(&run);
    std::thread::spawn(move || {
        let mut failed = Vec::new();
        for m in &models {
            let mut a = a.clone();
            a.enhance_model.clone_from(m);
            match maker(&a, &paths) {
                Ok(o) if o.exit == 0 => {}
                // Each failed call with its own reason, the service's
                // words for one it rejected (GitHub issue 108).
                Ok(o) => failed.push(format!("{m}: {}", crate::theme_generate::failure(&o))),
                Err(e) => failed.push(format!("{m}: {e:#}")),
            }
        }
        let v = if failed.is_empty() {
            json!({"state": "done", "at_ms": now_ms()})
        } else {
            json!({"state": "failed", "why": failed.join("; "), "at_ms": now_ms()})
        };
        let _ = fs::write(making_path(&run, &cell), v.to_string());
        making_set(&run, &cell, false);
    });
    Ok(())
}

/// `GET api/poses/recipe-check`: what `gp theme pose recipe-check` prints,
/// for a page (GitHub issue 115): each approved pose of the run with its
/// recipe's state, the fields that say unknown and the pictures it names
/// that the run no longer has, and the counts. A pose kept as approved
/// by a decision that stands (`gp theme pose keep`) has the decision's
/// words as `kept`, and the state `kept` when its recipe lacks only
/// fields that say unknown; a decision that no longer counts is
/// `kept_fallen`, with why. Reads only.
fn recipe_check_reply(run: &Path) -> Value {
    let all = gp_mcp::pose::recipe_check(run);
    let count = |f: &dyn Fn(&gp_mcp::pose::Checked) -> bool| all.iter().filter(|c| f(c)).count();
    let complete = count(&gp_mcp::pose::Checked::complete);
    let settled = count(&gp_mcp::pose::Checked::settled);
    json!({
        "poses": all.iter().map(|c| {
            let mut v = json!({
                "cell": c.cell,
                "state": if c.complete() {
                    "complete"
                } else if c.settled() {
                    "kept"
                } else {
                    "incomplete"
                },
                "recipe": c.recipe,
                "unknown": c.unknown,
                "missing": c.missing,
            });
            if let Some(k) = &c.kept {
                v["kept"] = json!(k);
            }
            if let Some(k) = &c.kept_fallen {
                v["kept_fallen"] = json!(k);
            }
            v
        }).collect::<Vec<_>>(),
        "approved": all.len(),
        "complete": complete,
        "kept": settled - complete,
        "all_settled": settled == all.len(),
        "with_unknown": count(&|c| !c.unknown.is_empty()),
        "with_missing": count(&|c| !c.missing.is_empty()),
        "all_complete": complete == all.len(),
        "text": crate::theme_pose::check_text(&all),
    })
}

/// A prune of the run as `gp theme pose prune` gives it (`write`: with
/// --write), with the command's own words as `text`.
fn prune_reply(run: &Path, keep: usize, write: bool) -> Result<Value, String> {
    let p = gp_mcp::pose::prune(run, keep, write)?;
    let mut v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    v["run"] = json!(run);
    v["keep"] = json!(keep);
    v["text"] = json!(crate::theme_pose::prune_text(&p));
    Ok(v)
}

/// `POST api/poses/prune` (`{"keep": N, "expect_bytes": B}`): takes the
/// older candidates' pictures away, as `gp theme pose prune --write`, when
/// the list as it stands now still sums to the bytes the person was shown;
/// else 409 with the list as it is now, and nothing is removed.
fn prune_write(run: &Path, v: &Value, home_only: &str) -> Response {
    let keep = match &v["keep"] {
        Value::Null => Some(0),
        k => k.as_u64().and_then(|k| usize::try_from(k).ok()),
    };
    let (Some(keep), Some(expect)) = (keep, v["expect_bytes"].as_u64()) else {
        return Response::error(
            400,
            "say {\"keep\": N, \"expect_bytes\": B}: B the bytes the list (GET api/poses/prune?keep=N) said would go",
        );
    };
    // The list and the write under one hold, so no other prune of this
    // server takes pictures between them.
    static PRUNING: Mutex<()> = Mutex::new(());
    let _held = PRUNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = match gp_mcp::pose::prune(run, keep, false) {
        Ok(p) => p,
        Err(e) => return Response::error(500, &e),
    };
    if now.bytes != expect {
        let mut list = prune_reply(run, keep, false).unwrap_or(Value::Null);
        list["error"] = json!(format!(
            "the list has changed: {} bytes would go now, not the {expect} you were shown; nothing was removed. Read the list again",
            now.bytes
        ));
        let mut r = Response::json(&list);
        r.status = 409;
        return r;
    }
    match prune_reply(run, keep, true) {
        Ok(mut v) => {
            // The lines it marked are approved poses' and in the home alone.
            if now.bytes > 0 {
                v["home_only"] = json!(home_only);
            }
            Response::json(&v)
        }
        Err(e) => Response::error(500, &e),
    }
}

/// A candidate as a remake names it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct RemakePicture {
    sha256: String,
    /// The share of the original's outline it keeps, when measured.
    outline: Option<f64>,
    round: u32,
    model: String,
}

impl RemakePicture {
    fn of(c: &gp_mcp::pose::Candidate) -> Self {
        Self {
            sha256: c.sha256.clone(),
            outline: c.outline,
            round: c.round,
            model: c.model.clone(),
        }
    }
}

/// One paid call of a remake: `waiting`, `making`, `made` (with the
/// candidate it added) or `failed` (with why).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RemakeCall {
    model: String,
    state: String,
    why: Option<String>,
    new: Option<RemakePicture>,
}

/// One pose of a remake: its state (`waiting`, `making`, `made`, or
/// `failed` with why when any of its calls failed), the candidate that was
/// approved when the remake started (none for an open pose), the newest
/// candidate the remake added, and each call.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RemakePose {
    cell: String,
    state: String,
    why: Option<String>,
    approved: Option<RemakePicture>,
    new: Option<RemakePicture>,
    calls: Vec<RemakeCall>,
    /// Anything else to say: the approved picture could not be put back
    /// into its cell of the run's sheet.
    note: Option<String>,
}

/// A remake (`POST api/poses/remake`; GitHub issue 115): the poses named,
/// each made again beside what it has, kept as `RUN/remakes/ID.json` as it
/// goes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Remake {
    id: String,
    /// `making` until every pose is made or failed, then `done`.
    state: String,
    started_ms: u64,
    /// How many paid calls it started.
    calls: usize,
    poses: Vec<RemakePose>,
}

impl Remake {
    fn settle(&mut self) {
        let open = |p: &RemakePose| p.state == "waiting" || p.state == "making";
        self.state = if self.poses.iter().any(open) {
            "making"
        } else {
            "done"
        }
        .to_owned();
    }
}

/// What makes one call of a pose: `gp theme generate`'s run, but in the
/// server's tests, which have no ROM to cut a piece from.
pub(crate) type Maker =
    Arc<dyn Fn(&crate::theme_generate::GenerateArgs, &Paths) -> Result<Outcome> + Send + Sync>;

/// The tests' makers, by run folder.
#[cfg(test)]
static REMAKE_MAKERS: Mutex<Vec<(PathBuf, Maker)>> = Mutex::new(Vec::new());

fn remake_maker(run: &Path) -> Maker {
    #[cfg(test)]
    if let Some((_, m)) = REMAKE_MAKERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, _)| r == run)
    {
        return m.clone();
    }
    let _ = run;
    Arc::new(crate::theme_generate::run)
}

/// How many poses of one remake are being made at a time; the rest wait
/// their turn in the order given. The editor's GENERATE has no such limit:
/// each pose pressed there is a call of its own at once.
const REMAKE_AT_ONCE: usize = 4;

/// The remakes this server started, by run folder.
static REMAKES: Mutex<Vec<(PathBuf, Arc<Mutex<Remake>>)>> = Mutex::new(Vec::new());

fn remake_path(run: &Path, id: &str) -> PathBuf {
    run.join("remakes").join(format!("{id}.json"))
}

fn remake_save(run: &Path, r: &Remake) {
    let f = remake_path(run, &r.id);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(f, serde_json::to_string(r).unwrap_or_default());
}

/// `GET api/poses/remake/ID`: the remake as it stands. One this server is
/// not running (gp serve restarted) is read from its file, and a pose it
/// left unfinished is failed, as a GENERATE cut off the same way is.
fn remake_show(run: &Path, id: &str) -> Option<Value> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let live = REMAKES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, m)| {
            r == run
                && m.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .id
                    == id
        })
        .map(|(_, m)| m.clone());
    if let Some(m) = live {
        let r = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        return serde_json::to_value(&*r).ok();
    }
    let mut r: Remake =
        serde_json::from_str(&fs::read_to_string(remake_path(run, id)).ok()?).ok()?;
    for p in &mut r.poses {
        if p.state == "waiting" || p.state == "making" {
            p.state = "failed".to_owned();
            p.why = Some(
                "gp serve restarted while it was being made: a call may have finished at the image service; ask the agent to pick it up from the ledger without paying again"
                    .to_owned(),
            );
        }
    }
    r.settle();
    serde_json::to_value(&r).ok()
}

/// The poses of a character: those whose record names it, as a
/// character's pose or as a layered pose's character, in the sheets' order.
fn character_cells(run: &Path, name: &str) -> Vec<String> {
    gp_mcp::pose::list(run)["poses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["cell"].as_str())
        .filter(|c| {
            gp_mcp::pose::read(run, c).is_some_and(|r| {
                r.character == name || r.layers.as_ref().is_some_and(|l| l.character == name)
            })
        })
        .map(str::to_owned)
        .collect()
}

/// `POST api/poses/remake` (`{"character": NAME}` or `{"cells": [...]}`,
/// with `"models": [...]`, default the run's own, and `"each": N`, default
/// 1): makes each named pose again with the words and references it keeps
/// now, exactly the call the editor's GENERATE would make for it, and
/// writes none of its words. An approved pose stays approved: its record
/// is not written, its new picture is one more candidate beside the
/// approved one, and the approved picture is put back into its cell of the
/// run's sheet when the calls end. Paid: one call a pose, a model and a
/// round. It follows GENERATE's rules: refused whole, with nothing
/// started, while any named pose is being made, in the moment gp serve
/// moves onto a new build, and for a look anchor with no picked picture
/// without `"anchor": true`. A pose's calls go one after another, and at
/// most [`REMAKE_AT_ONCE`] poses are being made at a time, the rest
/// `waiting` in the order given. It answers at once with the remake as it
/// stands.
fn remake_start(paths: &Paths, run: &Path, v: &Value) -> Result<Value, (u16, String)> {
    use gp_mcp::pose;
    let no = |s: u16, e: String| Err((s, e));
    let mut cells: Vec<String> = match (v["character"].as_str(), v["cells"].as_array()) {
        (Some(name), None) => {
            let c = character_cells(run, name);
            if c.is_empty() {
                return no(404, format!("no pose of this run is of a character {name}"));
            }
            c
        }
        (None, Some(c)) => c
            .iter()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let mut seen = BTreeSet::new();
    cells.retain(|c| seen.insert(c.clone()));
    if cells.is_empty() {
        return no(
            400,
            "say which poses: {\"character\": NAME} or {\"cells\": [CELL, ...]}".to_owned(),
        );
    }
    let each = match &v["each"] {
        Value::Null => 1,
        n => match n.as_u64() {
            Some(n @ 1..=4) => n as usize,
            _ => return no(400, "each: a number of rounds from 1 to 4".to_owned()),
        },
    };
    let mut models: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str().map(str::to_owned))
        .collect();
    if let Some(m) = models.iter().find(|m| !POSE_MODELS.contains(&m.as_str())) {
        return no(
            400,
            format!(
                "{m} is not a model the pose editor offers: {}",
                POSE_MODELS.join(", ")
            ),
        );
    }
    let known: Vec<String> = pose::list(run)["poses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["cell"].as_str().map(str::to_owned))
        .collect();
    for c in &cells {
        if !known.contains(c) && pose::read(run, c).is_none() {
            return no(404, format!("{c} is no pose of this run"));
        }
    }
    // GENERATE's own refusals, for the whole remake before anything is
    // paid: a pose being made, and the moment of a move onto a new build.
    if let Some(c) = cells.iter().find(|c| making_now(run, c)) {
        return no(
            409,
            format!("{c} is being made already: nothing was started; ask again when it has ended"),
        );
    }
    if crate::serve::reload::sealed() {
        return no(
            409,
            "gp serve is moving onto a newly published gp this moment: ask again in a few seconds, so no call is cut off"
                .to_owned(),
        );
    }
    let mut plan = Vec::new();
    let followers = pose::followers_all(run);
    for c in &cells {
        let record = pose::read(run, c);
        let approved = record.as_ref().is_some_and(|r| r.approved);
        let picked = record.map(|r| r.picked).unwrap_or_default();
        // A look anchor's followers copy its picked picture, else its
        // last: an anchor with a picked one changes nothing for them, and
        // one with none is made again only on the person's word.
        let follow = followers.get(c).cloned().unwrap_or_default();
        if !follow.is_empty() && picked.is_empty() && v["anchor"] != true {
            return no(
                409,
                format!(
                    "{c} is a look anchor with no picked picture: {} would copy its new one ({}). To make it again all the same, send \"anchor\": true",
                    if follow.len() == 1 {
                        "1 pose".to_owned()
                    } else {
                        format!("{} poses", follow.len())
                    },
                    follow.join(", ")
                ),
            );
        }
        let mut a = pose_call_args(run, c, !follow.is_empty(), None).map_err(|e| (409, e))?;
        a.beside_approved = approved;
        a.origin = Some("remake".to_owned());
        let was = approved
            .then(|| {
                pose::candidates(run, c)
                    .into_iter()
                    .find(|x| x.sha256 == picked)
            })
            .flatten();
        plan.push((c.clone(), a, was));
    }
    if models.is_empty() {
        models.push(plan[0].1.enhance_model.clone());
    }
    let calls: Vec<String> = (0..each).flat_map(|_| models.iter().cloned()).collect();
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let id = format!(
        "{:x}n{}",
        now_ms(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    );
    let remake = Remake {
        id,
        state: "making".to_owned(),
        started_ms: now_ms(),
        calls: plan.len() * calls.len(),
        poses: plan
            .iter()
            .map(|(c, _, was)| RemakePose {
                cell: c.clone(),
                state: "waiting".to_owned(),
                why: None,
                approved: was.as_ref().map(RemakePicture::of),
                new: None,
                calls: calls
                    .iter()
                    .map(|m| RemakeCall {
                        model: m.clone(),
                        state: "waiting".to_owned(),
                        why: None,
                        new: None,
                    })
                    .collect(),
                note: None,
            })
            .collect(),
    };
    remake_save(run, &remake);
    let reply = serde_json::to_value(&remake).map_err(|e| (500, e.to_string()))?;
    let shared = Arc::new(Mutex::new(remake));
    REMAKES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((run.to_owned(), shared.clone()));
    let make = remake_maker(run);
    for (c, _, _) in &plan {
        making_set(run, c, true);
        let _ = fs::write(
            making_path(run, c),
            json!({"state": "making", "at_ms": now_ms()}).to_string(),
        );
    }
    // At most REMAKE_AT_ONCE poses' calls at a time: that many threads
    // take the poses in the order given, and the rest wait.
    let workers = REMAKE_AT_ONCE.min(plan.len());
    let queue: Arc<Mutex<std::collections::VecDeque<_>>> =
        Arc::new(Mutex::new(plan.into_iter().enumerate().collect()));
    for _ in 0..workers {
        let (paths, run, shared, make, queue) = (
            paths.clone(),
            run.to_owned(),
            shared.clone(),
            make.clone(),
            queue.clone(),
        );
        std::thread::spawn(move || {
            loop {
                // A pose is taken and said to be making under one hold of
                // the queue, so none reads as begun before an earlier one.
                let next = {
                    let mut q = queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let next = q.pop_front();
                    if let Some((i, _)) = &next {
                        let mut r = shared
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        r.poses[*i].state = "making".to_owned();
                        remake_save(&run, &r);
                    }
                    next
                };
                let Some((i, (cell, a, was))) = next else {
                    break;
                };
                remake_pose(&paths, &run, &shared, i, &cell, &a, was.as_ref(), &make);
            }
        });
    }
    Ok(reply)
}

/// One pose's calls of a remake, one after another, in a thread of their
/// own: each call's new candidate is the one the pose did not have before
/// it. The pose's record is never written here.
#[allow(clippy::too_many_arguments)]
fn remake_pose(
    paths: &Paths,
    run: &Path,
    shared: &Mutex<Remake>,
    i: usize,
    cell: &str,
    a: &crate::theme_generate::GenerateArgs,
    approved: Option<&gp_mcp::pose::Candidate>,
    make: &Maker,
) {
    use gp_mcp::pose;
    let change = |f: &dyn Fn(&mut RemakePose)| {
        let mut r = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut r.poses[i]);
        r.settle();
        remake_save(run, &r);
    };
    let models: Vec<String> = {
        let r = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        r.poses[i].calls.iter().map(|c| c.model.clone()).collect()
    };
    let mut failed = Vec::new();
    for (k, m) in models.iter().enumerate() {
        change(&|p| p.calls[k].state = "making".to_owned());
        let had: BTreeSet<String> = pose::candidates(run, cell)
            .into_iter()
            .map(|c| c.sha256)
            .collect();
        let mut a = a.clone();
        a.enhance_model.clone_from(m);
        let why = match make(&a, paths) {
            Ok(o) if o.exit == 0 => None,
            Ok(o) => Some(crate::theme_generate::failure(&o)),
            Err(e) => Some(format!("{e:#}")),
        };
        let new = pose::candidates(run, cell)
            .into_iter()
            .rfind(|c| !had.contains(&c.sha256))
            .map(|c| RemakePicture::of(&c));
        if let Some(w) = &why {
            failed.push(format!("{m}: {w}"));
        }
        change(&|p| {
            let c = &mut p.calls[k];
            c.state = if why.is_some() { "failed" } else { "made" }.to_owned();
            c.why.clone_from(&why);
            // A call that ended well with no new candidate drew a picture
            // the pose already has, byte for byte.
            if why.is_none() && new.is_none() {
                c.why = Some("the same picture as a candidate the pose already has".to_owned());
            }
            c.new.clone_from(&new);
            if new.is_some() {
                p.new.clone_from(&new);
            }
        });
    }
    // A call pastes its result into the pose's cell of the run's sheet;
    // an approved pose's cell holds its approved picture again, so a later
    // fit of the sheet draws what was approved. A run folder with no sheet
    // for the cell (one made from the theme's source) had no paste, so
    // there is nothing to put back.
    let mut note = None;
    if let Some(was) = approved
        && let Some(p) = crate::theme_generate::paste_of(run, cell)
        && !crate::theme_generate::no_sheet(&p)
        && let Err(e) = crate::theme_generate::paste(&pose::picture(run, cell, &was.sha256), &p)
    {
        note = Some(format!(
            "the approved picture was not put back into its cell of the run's sheet: {e:#}"
        ));
    }
    let end = if failed.is_empty() {
        json!({"state": "done", "at_ms": now_ms()})
    } else {
        json!({"state": "failed", "why": failed.join("; "), "at_ms": now_ms()})
    };
    let _ = fs::write(making_path(run, cell), end.to_string());
    making_set(run, cell, false);
    change(&|p| {
        p.state = if failed.is_empty() { "made" } else { "failed" }.to_owned();
        p.why = (!failed.is_empty()).then(|| failed.join("; "));
        p.note.clone_from(&note);
    });
}

/// APPROVE: the candidate (default the pose's last) pasted into its cell
/// of the run's sheet and fitted into the theme (`gp theme fit --large
/// --only CELL`, when the run names its theme), then the pose locked.
/// `banks` is the board's word on each picture's colour banks
/// ([`board_banks`]): the fit's bank comes from it, and a plain fit drops
/// the pose's banked pictures it no longer writes. With `repo`, what the
/// fit wrote also goes on a model gate card for the games repo's theme
/// ([`super::approve_card`]): the card's `{ask, patch, files, after}`, null
/// when nothing was fitted or the repo has it all, or `{error}` when no
/// card could be made (the approval stands in the copy either way). With
/// it, each picture of the pose the fit named and did not write, as the
/// fit's JSON says it (`cell`, `picture`, `why`; GitHub issue 239).
fn pose_approve(
    run: &Path,
    cell: &str,
    sha: Option<&str>,
    into: Option<&Path>,
    banks: Option<&BTreeMap<String, BTreeSet<u8>>>,
    repo: Option<&RepoTheme>,
) -> Result<(Value, Vec<Value>), String> {
    use gp_mcp::pose;
    let cands = pose::candidates(run, cell);
    let c = match sha {
        Some(s) => cands.iter().find(|c| c.sha256 == s),
        None => cands.last(),
    }
    .ok_or_else(|| format!("{cell} has no such candidate"))?;
    // A pruned candidate has its words and no picture to fit.
    if c.pruned {
        return Err(format!(
            "{cell}: candidate {} was pruned, so its picture is gone and it can't be approved",
            c.sha256
        ));
    }
    // A cell that is a part of its picture (`gp theme pose part`) is
    // approved in its record alone: pasted and fitted, it would be written
    // as the whole picture. An element record takes the pick by its hash
    // and builds the file the theme lays over the picture.
    if is_part(run, cell) {
        pose::approve_placed(run, cell, Some(&c.sha256), None)?;
        return Ok((
            json!({
                "part": true,
                "note": format!(
                    "{cell} is a part of its picture, so its pick is kept in its record and nothing was fitted into the theme: the game draws what it drew. An element record that takes pose:{cell}@{} builds the file the theme lays over the picture.",
                    c.sha256
                ),
            }),
            Vec::new(),
        ));
    }
    // The pose is its candidate's character's before the bank is decided
    // by him (GitHub issue 144).
    pose::take_character_of(run, cell, &c.sha256)?;
    let mut fitted: Option<(PathBuf, super::approve_card::Before)> = None;
    let mut not_written: Vec<Value> = Vec::new();
    // Where the frame's result goes, with the pose's figure box when its
    // record has one: the record's box wins over the kept paste, so a
    // candidate made before the box was set is placed by it.
    if let Some(p) = crate::theme_generate::paste_of(run, cell) {
        // The fit's bank is decided before the paste, so a pose with no
        // bank to go under is refused with nothing changed (GitHub issue
        // 137).
        let args = enhance_args(run).ok();
        let target = args
            .as_ref()
            .and_then(|a| Some((a, into.unwrap_or(a.theme.as_deref()?), a.sheets.as_ref()?)));
        // A pose approved before keeps working with no bank said: it is
        // fitted as it was.
        let bank = match &target {
            Some((_, out, _)) => match pose_bank(run, out, cell, banks) {
                Ok(b) => b,
                Err(_) if pose::approved(run, cell) => None,
                Err(e) => {
                    return Err(format!(
                        "{cell}: {e}. It isn't approved, and nothing was changed"
                    ));
                }
            },
            None => None,
        };
        crate::theme_generate::paste(&pose::picture(run, cell, &c.sha256), &p)
            .map_err(|e| format!("{cell}: pasting the candidate into its sheet: {e:#}"))?;
        if let Some((a, out, sheets)) = target {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let before = super::approve_card::Before::of(out);
            // A theme drawn at more pixels a game pixel than the pose's
            // sheet is fitted from a larger copy of that sheet with the
            // candidate pasted whole, so the picture keeps the detail the
            // run's sheet has no room for (GitHub issue 228: a pose of a
            // sheet at 3 approved into a theme at 8). The run's sheet
            // above is its record all the same.
            let larger = match crate::theme_refit::theme_scale(out) {
                Some(scale) => crate::theme_refit::sheets_at_scale(
                    run,
                    cell,
                    &pose::picture(run, cell, &c.sha256),
                    scale,
                )
                .map_err(|e| format!("{cell}: a sheet at the theme's scale: {e:#}"))?,
                None => None,
            };
            let larger_sheets = larger.as_ref().map(|d| d.path().join("sheets"));
            let sheets_line = larger.as_ref().and_then(|_| {
                crate::theme_build::side_text(art_dir(out), crate::theme_fit_large::MADE_FROM)
                    .ok()?
                    .lines()
                    .find(|l| l.starts_with("sheets "))
                    .map(str::to_owned)
            });
            let o = std::process::Command::new(exe)
                .args(["--json", "theme", "fit"])
                .arg(&a.game)
                .arg("--sheets")
                .arg(larger_sheets.as_deref().unwrap_or(sheets))
                .arg("--large")
                .arg("-o")
                .arg(out)
                .args(["--only", cell])
                .args(
                    bank.map(|b| vec!["--bank".to_owned(), b.to_string()])
                        .unwrap_or_default(),
                )
                .output()
                .map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(format!(
                    "{cell}: gp theme fit --large didn't fit it, so it isn't approved: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                ));
            }
            // The pictures of the pose the fit named and left as they were.
            not_written = serde_json::from_slice::<Value>(&o.stdout)
                .ok()
                .and_then(|v| v["not_written"].as_array().cloned())
                .unwrap_or_default();
            if let Some(from) = &larger_sheets {
                crate::theme_refit::after_fit_at_scale(
                    run,
                    from,
                    &art_dir(out),
                    sheets_line.as_deref(),
                );
            }
            if bank.is_none()
                && let Some(b) = banks
            {
                drop_stale_banks(run, out, cell, b)?;
            }
            fitted = Some((out.to_path_buf(), before));
        }
    }
    // The approval keeps where the candidate was pasted with the rest of
    // what made it (GitHub issue 114).
    let placed = crate::theme_generate::paste_of(run, cell).map(|p| pose::Placed {
        rect: p.rect,
        fit_to: p.fit_to,
        figure: p.figure,
        placement: String::new(),
    });
    pose::approve_placed(run, cell, Some(&c.sha256), placed)?;
    let (Some((copy, before)), Some(r)) = (fitted, repo) else {
        return Ok((Value::Null, not_written));
    };
    let a = super::approve_card::Approval {
        home: r.home,
        game: r.game,
        game_dir: r.game_dir,
        theme: r.theme,
        copy: &copy,
        before: &before,
        run,
        cell,
        sha: &c.sha256,
    };
    // A card that could not be raised is said where the one who lands
    // reads it, not in the page's reply alone (GitHub issue 266).
    let card = super::approve_card::raise(&a).unwrap_or_else(|e| {
        eprintln!("approve {cell}: the approval is entered, but nothing brings it into the games checkout: {e:#}");
        json!({"error": format!("{e:#}")})
    });
    Ok((card, not_written))
}

/// Where an approval's card brings it: the games checkout's folder of the
/// game and the theme's id there.
struct RepoTheme<'a> {
    home: &'a Path,
    game: &'a str,
    game_dir: &'a Path,
    theme: &'a str,
}

/// THEMES's view: the content packages the person's registry
/// (`$GP_HOME/registry/catalog.toml`) offers for this game, and the files
/// of the game's theme kit (games/GAME/themes/kit).
fn themes(s: &Server) -> Value {
    let catalog = s.paths.home.join("registry").join("catalog.toml");
    let suffix = format!("/{}", s.game);
    let list: Vec<Value> = fs::read_to_string(&catalog)
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("package").and_then(|p| p.as_array()).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            p.get("kind").and_then(|k| k.as_str()) == Some("content")
                && p.get("for_games")
                    .and_then(|g| g.as_array())
                    .is_some_and(|g| {
                        g.iter()
                            .any(|n| n.as_str().is_some_and(|n| n.ends_with(&suffix)))
                    })
        })
        .map(|p| {
            json!({
                "name": p.get("name").and_then(|v| v.as_str()),
                "title": p.get("title").and_then(|v| v.as_str()),
                "latest": p.get("latest").and_then(|v| v.as_str()),
            })
        })
        .collect();
    let mut kit: Vec<String> = s
        .rebuild
        .as_ref()
        .and_then(|r| fs::read_dir(r.game.join("themes").join("kit")).ok())
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    kit.sort();
    json!({
        "registry": catalog.is_file().then(|| catalog.display().to_string()),
        "themes": list,
        "kit": kit,
    })
}

/// The sealed runs (`$GP_HOME/sealed/GAME/`: its top folder's clips and the
/// page's `sealed-run/clips/`), by an id the page names them with. Read
/// only when the person opens the sealed view; nothing is written.
fn sealed_runs(home: &Path, game: &str) -> Vec<(String, PathBuf)> {
    let top = home.join("sealed").join(game);
    let mut out = Vec::new();
    for (dir, prefix) in [
        (top.clone(), ""),
        (top.join(SEALED_ROW).join("clips"), "sealed-run-"),
    ] {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "toml") && p.with_extension("log").is_file() {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let id = format!("{prefix}{stem}");
                if super::name_ok(&id) {
                    out.push((id, p));
                }
            }
        }
    }
    out.sort();
    out
}

/// A sealed run's whole input log from power-on, for the page's original.
fn sealed_log(home: &Path, toml: &Path) -> Result<String> {
    let t: toml::Table = toml::from_str(&fs::read_to_string(toml)?)?;
    let own = fs::read_to_string(toml.with_extension("log"))?;
    let Some(sha) = t.get("path").and_then(|v| v.as_str()) else {
        return Ok(own);
    };
    let start = t
        .get("start")
        .and_then(|v| v.as_integer())
        .unwrap_or(0)
        .max(0) as usize;
    let mut log = clip_paths::read_path(home, sha)?;
    log.frames.truncate(start);
    let clip = gp_evidence::InputLog::parse(&own)
        .map_err(|e| anyhow::anyhow!("{}: {e}", toml.display()))?;
    log.frames.extend(clip.frames);
    Ok(log.to_text())
}

/// The mechanic the agent is on now (or `?mechanic=NAME`) and its newest
/// clip: the page loops it while the person is idle.
fn working(s: &Server, asked: Option<&str>) -> Result<Response> {
    let q = read_queue(&s.queue_file()?);
    let Some(m) = q
        .iter()
        .find(|r| match asked {
            Some(a) => r["mechanic"] == json!(a),
            None => r["status"] == json!("agent working"),
        })
        .and_then(|r| r["mechanic"].as_str())
    else {
        return Ok(Response::json(&json!({"mechanic": null})));
    };
    let Ok(w) = Session::open(&s.paths, &s.game, m) else {
        return Ok(Response::json(&json!({"mechanic": null})));
    };
    let st = w.state()?;
    let Some(c) = st["clips"].as_array().and_then(|c| c.last()).cloned() else {
        return Ok(Response::json(&json!({"mechanic": m, "busy": st["busy"]})));
    };
    let n = c["n"].as_u64().unwrap_or(0);
    let (log, _) = clip_paths::full_log(&s.paths.home, &w.dir, n)?;
    Ok(Response::json(
        &json!({"mechanic": m, "busy": st["busy"], "clip": c, "log": log}),
    ))
}

/// `POST /api/clips`: a clip filed under the mechanic the page names,
/// whatever is open now. Either a path, a start on it and the clip's own
/// inputs, or a full log from power-on and a start.
/// `GET /api/screen`: the agent's last ask for the screen, what the page
/// reported last, and each of the person's themes for the game with the
/// time its newest file was written, so the page shows a theme's change
/// by itself.
fn screen_state(s: &Server) -> Result<Response> {
    let home = &s.paths.home;
    let ask = gp_mcp::screen::ask_of(home, &s.game).map_err(anyhow::Error::msg)?;
    let shown = gp_mcp::screen::shown_of(home, &s.game).map_err(anyhow::Error::msg)?;
    let work = gp_mcp::screen::work_of(home, &s.game).map_err(anyhow::Error::msg)?;
    let themes: serde_json::Map<String, Value> = super::live::theme_times(&s.paths, &s.game)
        .into_iter()
        .map(|(id, t)| (id, json!(t)))
        .collect();
    // The page's staged copies of the game's themes behind the games
    // checkout: each with no work of its own staged again (its stamp in
    // `themes` then changes and the page draws the checkout's theme), the
    // rest named with the command that stages them (GitHub issue 264).
    let behind = crate::theme_look::restage::follow_checkout_now_and_then(&s.paths, &s.game);
    Ok(Response::json(
        &json!({"ask": ask, "shown": shown, "work": work, "themes": themes, "themes_behind": behind}),
    ))
}

/// `GET /api/screen/work-clip?id=ID`: a corpus clip of the game, as the
/// screen plays it while it follows a refine: its play from power-on, the
/// frame it starts at and its length, with the mapping's draw sites
/// (`draw_sites`) for the screen to record the original's random draws at
/// and hand to the model, as for a session clip (`draws` is null: a corpus
/// clip keeps none of its own).
fn screen_work_clip(s: &Server, req: &Request) -> Result<Response> {
    let Some(id) = req.param("id") else {
        return Ok(Response::error(400, "id is the corpus clip's"));
    };
    let Some(rb) = &s.rebuild else {
        return Ok(Response::error(404, "no games checkout: no corpus"));
    };
    let Ok(c) = crate::clip_score::corpus_clip(&rb.game, id) else {
        return Ok(Response::error(404, "no such corpus clip"));
    };
    let (log, start) = match c.log() {
        Ok(l) => l,
        Err(e) => return Ok(Response::error(404, &format!("{e:#}"))),
    };
    // A clip whose presses name NES buttons on an arcade game holds the
    // board's control bits, as scoring plays them: the page's board wants
    // them in its own spelling (gp-arcade-input 0).
    let log = crate::findings_clip::board_log(&s.rom, log)?;
    let frames = log.frames.len().saturating_sub(start);
    // The mapping's draw sites, so the screen records the original's
    // random draws from the replay and hands them to the model beside it.
    let sites = super::live::draw_sites_of(rb);
    Ok(Response::json(&json!({
        "id": id,
        "name": c.recipe.name,
        "start": start,
        "frames": frames,
        "log": log.to_text(),
        "draws": Value::Null,
        "draw_sites": sites,
    })))
}

/// `GET /api/screen/clip?n=N&mechanic=M`: where a clip starts on its play
/// and how long it is, for the screen to play it, with the original's
/// random draws kept with it (`draws`, or null) and the mapping's draw
/// sites (`draw_sites`, as `/api/rebuild/start` gives them).
fn screen_clip(s: &Server, req: &Request) -> Result<Response> {
    let Some(n) = req.param("n").and_then(|n| n.parse::<u64>().ok()) else {
        return Ok(Response::error(400, "n is the clip's number"));
    };
    let session = s.target(req.param("mechanic"))?;
    let f = session.dir.join(format!("clips/{n:03}.toml"));
    let Ok(text) = fs::read_to_string(&f) else {
        return Ok(Response::error(404, "no such clip"));
    };
    let t: toml::Table = toml::from_str(&text)?;
    // The original's random draws over the clip, kept when it was recorded
    // on the page, and the sites to record them at again when not: the
    // model beside the clip takes them, as it does live.
    let draws = fs::read_to_string(session.dir.join(format!("clips/{n:03}.draws"))).ok();
    let sites = s.rebuild().map_or(Value::Null, super::live::draw_sites_of);
    Ok(Response::json(&json!({
        "n": n,
        "mechanic": session.mechanic(),
        "start": t.get("start").and_then(|v| v.as_integer()),
        "frames": t.get("frames").and_then(|v| v.as_integer()),
        "note": t.get("note").and_then(|v| v.as_str()),
        "draws": draws,
        "draw_sites": sites,
    })))
}

/// POST api/report: the person's report from play (super::play_report,
/// GitHub issue 211). The report goes in the games checkout, naming the
/// asset under the pointer; a row in the home names the same asset and the
/// report, and links to the frame: the live play up to it as a clip of the
/// row (`path`, `start`, `inputs` as api/clips takes them), the clip shown
/// (`clip`), or the model's presses from its start (`model_frames`), kept
/// under the home. Answers the report's file, its number, the row and the
/// asset.
fn post_report(s: &Server, v: &Value) -> Result<Response> {
    use super::play_report as pr;
    let rb = match s.rebuild() {
        Ok(rb) => rb,
        Err(r) => return Ok(r),
    };
    let mut report = match pr::checked(v) {
        Ok(r) => r,
        Err(e) => return Ok(Response::error(400, &format!("{e:#}"))),
    };
    let theme = pr::theme_of(v["pictures"].as_str());
    let under: Vec<Value> = report["under"].as_array().cloned().unwrap_or_default();
    report["asset"] = pr::asset(&rb.game, theme, &under);
    report["game"] = json!(s.game);
    report["theme"] = json!(theme);
    report["by"] = json!("person");
    report["state"] = json!("open");
    report["at_ms"] = json!(gp_mcp::asks::now_ms());
    for k in ["view", "side"] {
        report[k] = json!(v[k].as_str());
    }
    for k in ["frame", "model_frame"] {
        report[k] = json!(v[k].as_u64());
    }
    // The row first, filed while the report is written, so the clip of the
    // play has a row to go to.
    let f = s.queue_file()?;
    let name = update_queue(&f, |q| {
        let taken: Vec<String> = q
            .iter()
            .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
            .collect();
        let name = pr::row_name(&report["asset"], &taken);
        q.push(
            json!({"mechanic": name, "status": "in line", "by": "person",
            "note": "A report from play, being filed."}),
        );
        Ok(name)
    })?;
    report["row"] = json!(name);
    let mut link = json!({});
    if let Some(path) = v["path"].as_str() {
        let start = v["start"].as_u64().unwrap_or(0);
        let r = post_clip(
            s,
            &json!({"path": path, "start": start, "inputs": v["inputs"], "mechanic": name,
                "note": "The play up to the frame the person pointed at.", "draws": v["draws"]}),
        );
        match r {
            Ok(r) if r.status == 200 => {
                let c: Value = serde_json::from_slice(&r.body).unwrap_or_default();
                let frame = v["frame"].as_u64().unwrap_or(start);
                link = json!({"clip": c["n"], "frames": pr::frames_to(start, frame)});
            }
            Ok(r) => eprintln!(
                "report {name}: the play wasn't kept as a clip: {}",
                String::from_utf8_lossy(&r.body)
            ),
            Err(e) => eprintln!("report {name}: the play wasn't kept as a clip: {e:#}"),
        }
    } else if v["clip"].is_object() {
        link = json!({"from_clip": v["clip"]});
    } else if let Some(t) = v["model_frames"]
        .as_str()
        .filter(|t| t.starts_with("gp-frames 1\n"))
    {
        let dir = s.paths.home.join("reports").join(&s.game);
        fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{name}.frames"));
        fs::write(&file, t)?;
        link = json!({"play": {"frames": file.display().to_string(),
            "frame": v["model_frame"], "look": theme}});
    }
    report["link"] = link.clone();
    let dir = pr::reports_dir(&rb.game, theme);
    let (n, file) = pr::write(&dir, &report)?;
    let top = rb.game.parent().unwrap_or(&rb.game);
    let rel = file
        .strip_prefix(top)
        .unwrap_or(&file)
        .display()
        .to_string();
    let mut row = pr::row(&name, &report, &rel);
    if let (Some(o), Some(l)) = (row.as_object_mut(), link.as_object()) {
        o.extend(l.clone());
    }
    update_queue(&f, |q| {
        match q.iter_mut().find(|r| r["mechanic"] == json!(name)) {
            Some(r) => *r = row.clone(),
            None => q.push(row.clone()),
        }
        Ok(())
    })?;
    Ok(Response::json(&json!({
        "report": rel,
        "n": n,
        "row": name,
        "asset": report["asset"],
        "link": link,
    })))
}

fn post_clip(s: &Server, v: &Value) -> Result<Response> {
    // A sealed run goes to the sealed store, whatever row is open.
    let sealed = v["sealed"] == json!(true);
    let session = if sealed {
        s.sealed()?
    } else {
        s.target(v["mechanic"].as_str())?
    };
    let note = v["note"].as_str().unwrap_or("");
    let Some(path) = v["path"].as_str() else {
        let n = session.add_clip(
            v["log"].as_str().context("log")?,
            v["start"].as_u64().context("start")?,
            note,
            "player",
        )?;
        return Ok(Response::json(
            &json!({"n": n, "again": false, "mechanic": session.mechanic()}),
        ));
    };
    let inputs = gp_evidence::input_log::InputLog::parse(v["inputs"].as_str().context("inputs")?)
        .map_err(|e| anyhow::anyhow!("the clip's inputs: {e}"))?;
    let start = v["start"].as_u64().context("start")? as usize;
    if inputs.frames.is_empty() {
        bail!("the clip has no frames");
    }
    let have = clip_paths::read_path(&s.paths.home, path)?.frames.len();
    if start > have {
        bail!("path {path} has {have} frames, not {start}");
    }
    // The state hash at the start takes a replay from the nearest cached
    // start, slow on a long play with a cold cache: the clip is saved and
    // answered first, and the hash is added to its .toml when the replay
    // ends.
    let (meta, log) = clip_paths::clip_fields(path, start, &inputs);
    // The original's random draws the page saw over the clip, when it
    // recorded them (a mapping with `score_draws`): checked before
    // anything is saved.
    let draws = match v["draws"].as_str() {
        Some(t) => Some(
            gp_sim::DrawScript::parse(t)
                .map(|d| d.text())
                .map_err(|e| anyhow::anyhow!("the clip's draws: {e}"))?,
        ),
        None => None,
    };
    let (n, again) = session.add_player_clip(meta, &log, note)?;
    if let Some(d) = draws
        && !again
    {
        fs::write(session.dir.join(format!("clips/{n:03}.draws")), d)?;
    }
    let kept = format!("sealed/{}/{SEALED_ROW}/clips/{n:03}", s.game);
    // The sealed-run row hears of it, by where it is kept and not by its
    // presses.
    if sealed
        && !again
        && let Ok(row) = s.session_named(SEALED_ROW)
    {
        let text = if note.is_empty() {
            "A sealed run."
        } else {
            note
        };
        row.turn_once(json!({"by": "player", "text": text, "clips": [], "sealed": kept}))?;
    }
    if !again {
        let (session, home, rom, path) = (
            session.clone(),
            s.paths.home.clone(),
            s.rom.clone(),
            path.to_owned(),
        );
        crate::deep_thread::spawn(move || {
            let hash =
                clip_paths::original_at(&home, &rom, &path, start).and_then(|o| o.state_hex());
            match hash {
                Ok(h) => {
                    if let Err(e) = session.set_clip_field(n, "state", h.into()) {
                        eprintln!("clip {n}: the state hash wasn't saved: {e:#}");
                    }
                }
                Err(e) => eprintln!("clip {n}: no state hash: {e:#}"),
            }
        });
    }
    if sealed {
        return Ok(Response::json(
            &json!({"n": n, "again": again, "sealed": kept}),
        ));
    }
    // Whether the clip shows what its row is after (its triage goal), once
    // it is saved, on the set it was recorded on: one that doesn't is
    // trouble (GitHub issue 155).
    if !again && let Some(rb) = &s.rebuild {
        let (session, paths, game, rom, dir) = (
            session.clone(),
            s.paths.clone(),
            s.game.clone(),
            s.rom.clone(),
            rb.game.clone(),
        );
        crate::deep_thread::spawn(move || {
            if let Err(e) = goal_of_handed_clip(&paths, &dir, &game, &session, &rom, n) {
                eprintln!("clip {n}: its row's goal wasn't checked: {e:#}");
            }
        });
    }
    Ok(Response::json(
        &json!({"n": n, "again": again, "mechanic": session.mechanic()}),
    ))
}

/// Checks clip `n` the person handed off to `session`'s row against the
/// row's goal (super::triage::clip_goal) and keeps the outcome on the clip
/// (`goal` met or missed, `goal_test`). A clip that misses it is trouble:
/// filed as the page's (crate::trouble::from_page), and the page marks the
/// clip MISSED ITS GOAL. A row with no goal is left as it is.
fn goal_of_handed_clip(
    paths: &Paths,
    game_dir: &std::path::Path,
    game: &str,
    session: &Session,
    rom: &[u8],
    n: u64,
) -> Result<()> {
    let row = session.mechanic().to_owned();
    let (log, start) = clip_paths::full_log(&paths.home, &session.dir, n)?;
    let log = gp_evidence::input_log::InputLog::parse(&log)
        .map_err(|e| anyhow::anyhow!("clip {n}: {e}"))?;
    let Some((met, test)) =
        super::triage::clip_goal(paths, game_dir, game, &row, rom, &log.frames, start)?
    else {
        return Ok(());
    };
    session.set_clip_field(n, "goal", if met { "met" } else { "missed" }.into())?;
    session.set_clip_field(n, "goal_test", test.clone().into())?;
    if !met {
        crate::trouble::from_page(
            paths,
            game,
            &format!(
                "Clip {n} handed off to {row} doesn't show what the row is after: its goal ({test}) never came to hold in the clip's frames"
            ),
            "on a clip the person handed off",
        )?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {

    /// A run whose sheets hold the hero's pose R15 (body 42, legs 24) and a
    /// guest's X01 (body 1a), and a theme with banked lines for both, as a
    /// mistaken bank-3 approval of the hero left it.
    fn banked_run_and_theme() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        std::fs::create_dir_all(run.join("sheets")).unwrap();
        std::fs::write(
            run.join("sheets/sheets.json"),
            super::json!({"sheets": [{"cells": [
                {"cell": "R15", "parts": [{"picture": "sprite-hero-42"}, {"picture": "sprite-hero_legs-24"}]},
                {"cell": "X01", "parts": [{"picture": "sprite-guest-1a"}]},
            ]}]})
            .to_string(),
        )
        .unwrap();
        let theme = d.path().join("rooftop-night");
        let art = theme.join("theme/art");
        std::fs::create_dir_all(&art).unwrap();
        for f in [
            "sprite-hero-42.png",
            "sprite-hero-42-bank3.png",
            "sprite-hero_legs-24-bank3.png",
            "sprite-guest-1a-bank3.png",
            "mug.png",
        ] {
            std::fs::write(art.join(f), b"png").unwrap();
        }
        std::fs::write(
            theme.join("theme/art.txt"),
            "gp-art 1\nscale 2\n\
             pic sprite-hero-42 art/sprite-hero-42.png 32 32 0 0\n\
             pic sprite-hero-42@3 art/sprite-hero-42-bank3.png 32 32 0 0\n\
             also sprite-hero-42@3 art/mug.png 8 8 4 4\n\
             also sprite-hero-42 art/mug.png 8 8 4 4\n\
             pic sprite-hero_legs-24@3 art/sprite-hero_legs-24-bank3.png 32 32 0 0\n\
             pic sprite-guest-1a@3 art/sprite-guest-1a-bank3.png 32 32 0 0\n",
        )
        .unwrap();
        std::fs::write(
            theme.join("theme/made-from.txt"),
            "gp-made-from 1\nsheets ~/sheets\n\
             cell s1 R15 sprite-hero-42@3 sprite-hero_legs-24@3\n\
             cell s1 X01 sprite-guest-1a@3\n\
             fit model sprite-hero-42 sprite-hero-42@3\n",
        )
        .unwrap();
        (d, run, theme)
    }

    /// The board's banks: the hero's codes in bank 3 alone, the guest's
    /// body in three banks (other guests drawn with the same code).
    fn rooftop_banks() -> std::collections::BTreeMap<String, std::collections::BTreeSet<u8>> {
        [
            ("sprite-hero-42", vec![3]),
            ("sprite-hero_legs-24", vec![3]),
            ("sprite-guest-1a", vec![0, 1, 3]),
        ]
        .into_iter()
        .map(|(n, k)| (n.to_owned(), k.into_iter().collect()))
        .collect()
    }

    /// GitHub issue 145: a character's bank that the board never shows
    /// the pose's figure in is refused, for a figure shown in one bank and
    /// in several; a bank it is shown in is taken.
    #[test]
    fn a_bank_the_board_never_shows_the_figure_in_is_refused() {
        let (_d, run, theme) = banked_run_and_theme();
        let banks = rooftop_banks();
        let e =
            super::pose_bank_for(&run, &theme, "R15", Some(&banks), "aguest", Some(1)).unwrap_err();
        assert!(
            e.contains(
                "aguest's colour bank is 1, and the board shows sprite-hero-42 in bank 3 only"
            ),
            "{e}"
        );
        assert_eq!(
            super::pose_bank_for(&run, &theme, "R15", Some(&banks), "aguest", Some(3)),
            Ok(None)
        );
        assert_eq!(
            super::pose_bank_for(&run, &theme, "R15", None, "aguest", Some(1)),
            Ok(Some(1))
        );
    }

    /// The row approve-bank-from-the-board's measure: approving a pose
    /// whose code the board shows for one figure (in one colour bank) is
    /// fitted plain, though the theme has a NAME@K line for it, and the
    /// banked lines, files and record it no longer writes go; the plain
    /// picture and everything else stay.
    #[test]
    fn approve_bank_one_figure_is_fitted_plain_and_its_banked_lines_go() {
        let (_d, run, theme) = banked_run_and_theme();
        let banks = rooftop_banks();
        assert_eq!(super::pose_bank(&run, &theme, "R15", None), Ok(Some(3)));
        assert_eq!(
            super::pose_bank(&run, &theme, "R15", Some(&banks)),
            Ok(None)
        );
        let dropped = super::drop_stale_banks(&run, &theme, "R15", &banks).unwrap();
        assert_eq!(dropped, ["sprite-hero-42@3", "sprite-hero_legs-24@3"]);
        let art = std::fs::read_to_string(theme.join("theme/art.txt")).unwrap();
        assert!(!art.contains("sprite-hero-42@3"), "{art}");
        assert!(!art.contains("sprite-hero_legs-24@3"), "{art}");
        for kept in [
            "pic sprite-hero-42 art/sprite-hero-42.png",
            "also sprite-hero-42 art/mug.png",
            "pic sprite-guest-1a@3",
        ] {
            assert!(art.contains(kept), "{kept}: {art}");
        }
        let art_dir = theme.join("theme/art");
        assert!(!art_dir.join("sprite-hero-42-bank3.png").exists());
        assert!(!art_dir.join("sprite-hero_legs-24-bank3.png").exists());
        for f in ["sprite-hero-42.png", "mug.png", "sprite-guest-1a-bank3.png"] {
            assert!(art_dir.join(f).exists(), "{f}");
        }
        let rec = std::fs::read_to_string(theme.join("theme/made-from.txt")).unwrap();
        assert!(!rec.contains("R15"), "{rec}");
        assert!(rec.contains("cell s1 X01 sprite-guest-1a@3\n"), "{rec}");
        assert!(rec.contains("fit model sprite-hero-42\n"), "{rec}");
        assert!(rec.contains("sheets ~/sheets\n"), "{rec}");
    }

    /// A pose whose code several guests share, each in its own colour bank,
    /// is fitted in its NAME@K bank and keeps its banked lines; a bank the
    /// board never shows the code in isn't taken.
    #[test]
    fn approve_bank_a_code_shared_across_banks_keeps_its_bank() {
        let (_d, run, theme) = banked_run_and_theme();
        let banks = rooftop_banks();
        assert_eq!(
            super::pose_bank(&run, &theme, "X01", Some(&banks)),
            Ok(Some(3))
        );
        assert!(
            super::drop_stale_banks(&run, &theme, "X01", &banks)
                .unwrap()
                .is_empty()
        );
        let mut elsewhere = banks.clone();
        elsewhere.insert("sprite-guest-1a".to_owned(), [0, 1].into());
        // Shown in two banks and under neither in the theme: no plain fit
        // (GitHub issue 137).
        let e = super::pose_bank(&run, &theme, "X01", Some(&elsewhere)).unwrap_err();
        assert!(e.contains("colour banks 0, 1,"), "{e}");
    }

    /// A run and a theme for GitHub issue 137. The sheets hold two poses
    /// of the new guest `aguest` (Y01 and Y02), a pose of a second guest
    /// `bguest` drawn with Y01's code (Z01), a pose of `ahost` drawn
    /// with a guest's code (H02), a pose with no character fitted plain
    /// before (P01) and the host's own pose (H01). The theme draws them
    /// all plain and cuts a box out of one. Returns the board's banks
    /// too: every guest code in banks 0 and 3, the host's in bank 0.
    #[allow(clippy::type_complexity)]
    fn two_bank_run_and_theme() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        std::path::PathBuf,
        std::collections::BTreeMap<String, std::collections::BTreeSet<u8>>,
    ) {
        use gp_mcp::{layers, pose};
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        std::fs::create_dir_all(run.join("sheets")).unwrap();
        std::fs::write(
            run.join("sheets/sheets.json"),
            super::json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "Y01", "parts": [{"picture": "sprite-guest-1a"}]},
                {"cell": "Y02", "parts": [{"picture": "sprite-guest-1b"}]},
                {"cell": "Z01", "parts": [{"picture": "sprite-guest-1a"}]},
                {"cell": "H02", "parts": [{"picture": "sprite-guest-1c"}]},
                {"cell": "P01", "parts": [{"picture": "sprite-guest-1d"}]},
                {"cell": "H01", "parts": [{"picture": "sprite-host-42"}]},
            ]}]})
            .to_string(),
        )
        .unwrap();
        let mut l = layers::Layers::default();
        l.theme.global = "Draw it in chalk.".into();
        for who in ["aguest", "bguest", "ahost"] {
            l.characters.insert(
                who.into(),
                layers::Words {
                    name: who.into(),
                    description: format!("He is {who}."),
                    ..layers::Words::default()
                },
            );
        }
        layers::write(&run, &l).unwrap();
        for (cell, who) in [
            ("Y01", "aguest"),
            ("Y02", "aguest"),
            ("Z01", "bguest"),
            ("H02", "ahost"),
        ] {
            pose::write(
                &run,
                &pose::Record {
                    cell: cell.into(),
                    layers: Some(layers::PoseLayers {
                        character: who.into(),
                        ..layers::PoseLayers::default()
                    }),
                    ..pose::Record::default()
                },
            )
            .unwrap();
        }
        let theme = d.path().join("alook");
        std::fs::create_dir_all(theme.join("theme/art")).unwrap();
        std::fs::write(
            theme.join("theme/art.txt"),
            "gp-art 1\nscale 2\n\
             pic sprite-guest-1a art/sprite-guest-1a.png 32 32 0 0\n\
             #+ recolor sprite-guest-1a box=1,1,4,4 9=-\n\
             pic sprite-guest-1d art/sprite-guest-1d.png 32 32 0 0\n\
             pic sprite-host-42 art/sprite-host-42.png 32 32 0 0\n",
        )
        .unwrap();
        std::fs::write(
            theme.join("theme/made-from.txt"),
            "gp-made-from 1\nsheets ~/sheets\ncell sheet-01 P01 sprite-guest-1d\n",
        )
        .unwrap();
        let banks = [
            ("sprite-guest-1a", vec![0, 3]),
            ("sprite-guest-1b", vec![0, 3]),
            ("sprite-guest-1c", vec![0, 3]),
            ("sprite-guest-1d", vec![0, 3]),
            ("sprite-host-42", vec![0]),
        ]
        .into_iter()
        .map(|(n, k)| (n.to_owned(), k.into_iter().collect()))
        .collect();
        (d, run, theme, banks)
    }

    /// GitHub issue 137: a new character's pose whose code the board shows
    /// in two banks has no bank to go under, so APPROVE refuses it with
    /// the banks and how to say one, and pastes and approves nothing. With
    /// the character's bank said it goes under that bank. A bank the
    /// board never shows the code in is refused.
    #[test]
    fn approve_bank_a_new_character_in_two_banks_needs_its_bank() {
        use gp_mcp::{layers, pose};
        let (d, run, theme, banks) = two_bank_run_and_theme();
        let e = super::pose_bank(&run, &theme, "Y01", Some(&banks)).unwrap_err();
        for part in [
            "sprite-guest-1a in colour banks 0, 3,",
            "aguest's",
            "gp theme pose make GAME THEME --character NAME --bank K",
            "--only Y01 --bank K",
        ] {
            assert!(e.contains(part), "{part}: {e}");
        }

        // APPROVE itself: a candidate, where it is pasted, and the run's
        // options naming the theme and the sheets.
        let pic = d.path().join("made.png");
        std::fs::write(&pic, b"made").unwrap();
        pose::add_candidate(
            &run,
            "Y01",
            &pic,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "Draw him.",
                refs: vec!["orig".into()],
            },
        )
        .unwrap();
        let sheet = run.join("sheets/sheet-01.png");
        std::fs::write(&sheet, b"sheet").unwrap();
        std::fs::create_dir_all(pose::frame_path(&run, "Y01").parent().unwrap()).unwrap();
        std::fs::write(
            pose::frame_path(&run, "Y01"),
            super::json!({"size": [16, 16], "paste": {
                "sheet": sheet, "rect": [0, 0, 16, 16], "grid": [16, 16],
            }})
            .to_string(),
        )
        .unwrap();
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: crate::theme_generate::GenerateArgs,
        }
        let a = <Cli as clap::Parser>::parse_from([
            "gp".as_ref(),
            "agame".as_ref(),
            "--style".as_ref(),
            "alook".as_ref(),
            "--enhance".as_ref(),
            "--theme".as_ref(),
            theme.as_os_str(),
            "--sheets".as_ref(),
            run.join("sheets").as_os_str(),
        ])
        .a;
        std::fs::write(
            crate::theme_generate::enhance_args_path(&run),
            serde_json::to_string(&a).unwrap(),
        )
        .unwrap();
        let art = std::fs::read(theme.join("theme/art.txt")).unwrap();
        let e = super::pose_approve(&run, "Y01", None, None, Some(&banks), None).unwrap_err();
        assert!(e.starts_with("Y01: the board shows"), "{e}");
        assert!(
            e.contains("It isn't approved, and nothing was changed"),
            "{e}"
        );
        assert!(!pose::approved(&run, "Y01"));
        assert_eq!(std::fs::read(&sheet).unwrap(), b"sheet");
        assert_eq!(std::fs::read(theme.join("theme/art.txt")).unwrap(), art);

        // The character's bank said: both his poses go under it.
        layers::set_bank(&run, "aguest", 3).unwrap();
        for cell in ["Y01", "Y02"] {
            assert_eq!(
                super::pose_bank(&run, &theme, cell, Some(&banks)),
                Ok(Some(3)),
                "{cell}"
            );
        }
        // The host's pose with a guest's code is not the guest's.
        assert!(super::pose_bank(&run, &theme, "H02", Some(&banks)).is_err());
        // A bank the board never shows the code in.
        layers::set_bank(&run, "aguest", 1).unwrap();
        let e = super::pose_bank(&run, &theme, "Y01", Some(&banks)).unwrap_err();
        assert!(e.contains("in banks 0, 3 only"), "{e}");
        assert!(layers::set_bank(&run, "aguest", 4).is_err());
        assert!(layers::set_bank(&run, "nobody", 3).is_err());
    }

    /// GitHub issue 137: with no bank said, a second pose of a character
    /// takes the bank his first is fitted under by the theme's record,
    /// and another character's pose does not. A picture the board shows
    /// in one bank is fitted plain, as is a pose the record says was
    /// fitted plain before.
    #[test]
    fn approve_bank_a_second_pose_takes_the_firsts_and_one_bank_is_plain() {
        let (_d, run, theme, banks) = two_bank_run_and_theme();
        let rec = theme.join("theme/made-from.txt");
        let had = std::fs::read_to_string(&rec).unwrap();
        std::fs::write(
            &rec,
            format!("{had}cell sheet-01 Y01 sprite-guest-1a@3\nfit model sprite-guest-1a@3\n"),
        )
        .unwrap();
        assert_eq!(
            super::pose_bank(&run, &theme, "Y02", Some(&banks)),
            Ok(Some(3))
        );
        assert!(super::pose_bank(&run, &theme, "H02", Some(&banks)).is_err());
        // The first pose's own line in the theme, as its fit leaves it.
        let art = theme.join("theme/art.txt");
        let lines = std::fs::read_to_string(&art).unwrap();
        std::fs::write(
            &art,
            format!("{lines}pic sprite-guest-1a@3 art/sprite-guest-1a-bank3.png 32 32 0 0\n"),
        )
        .unwrap();
        assert_eq!(
            super::pose_bank(&run, &theme, "Y01", Some(&banks)),
            Ok(Some(3))
        );
        // One bank: plain, whatever the character.
        assert_eq!(
            super::pose_bank(&run, &theme, "H01", Some(&banks)),
            Ok(None)
        );
        // Fitted plain before, by the record: plain again.
        assert_eq!(
            super::pose_bank(&run, &theme, "P01", Some(&banks)),
            Ok(None)
        );
        // No word from the board: the theme's line alone, as before.
        assert_eq!(super::pose_bank(&run, &theme, "Y01", None), Ok(Some(3)));
        assert_eq!(super::pose_bank(&run, &theme, "Y02", None), Ok(None));
    }

    /// GitHub issue 137, the wider fault: the game draws one set of sprite
    /// codes as several characters by colour bank, so a pose is cut in its
    /// character's bank. Two characters with a pose each of the same code,
    /// in banks 3 and 0, get different originals and different banks for
    /// their fits. An original kept in other colours is cut again once the
    /// bank is said, but only while no candidate was made from it. A pose
    /// of one bank is cut as before, with no bank, and an approved pose
    /// needs no bank.
    #[test]
    fn a_pose_is_cut_in_its_characters_colour_bank() {
        use gp_mcp::{layers, pose};
        use gp_theme::pix::Rgba;
        let (d, run, theme, banks) = two_bank_run_and_theme();
        let ctx = super::BankCtx {
            theme: theme.clone(),
            banks: Some(banks.clone()),
        };
        // The keeper stands in for the ROM: a piece whose colour says the
        // bank it was asked for, kept by GENERATE's own keep, with the
        // line of what made it.
        type Asked = Vec<(String, Option<u8>)>;
        let asked: Arc<Mutex<Asked>> = Arc::new(Mutex::new(Vec::new()));
        let (log, tmp) = (asked.clone(), d.path().to_owned());
        super::keeper_in_test(
            &run,
            Arc::new(move |run: &Path, cell: &str, bank: Option<u8>| {
                log.lock().unwrap().push((cell.to_owned(), bank));
                let mut p = Rgba::new(32, 32);
                p.pixels
                    .fill([40 + 50 * bank.map_or(0, |k| k + 1), 90, 30, 255]);
                let f = tmp.join(format!("{cell}.piece.png"));
                fs::write(&f, p.png()).unwrap();
                crate::theme_generate::keep_frame(run, cell, &f, 2, None).unwrap();
                let parts = vec!["sprite-guest-1x@0,0".to_owned()];
                crate::theme_pose_refs::note_made(
                    run,
                    cell,
                    &crate::theme_pose_refs::Made {
                        sha256: format!("{bank:?}"),
                        outline: String::new(),
                        parts: match bank {
                            Some(k) => crate::theme_generate::banked_parts(parts, k),
                            None => parts,
                        },
                        least: None,
                        scale: 2,
                        drawn: None,
                        rotate: 0,
                        gray: false,
                        ratio: "1:1".into(),
                        enlarge: true,
                        lines: false,
                        ground: None,
                        figure_box: None,
                        rules: None,
                        gp: String::new(),
                    },
                )
                .map_err(|e| e.to_string())
            }),
        );
        let original = |cell: &str| {
            let f = super::pose_original(&run, cell, Some(&ctx)).unwrap();
            fs::read(f).unwrap()
        };
        let last = || asked.lock().unwrap().last().cloned().unwrap();

        // No bank said yet: the page still gets an original, in the
        // colours the game showed the picture in most.
        assert!(super::piece_bank(&run, &ctx, "Y02").is_err());
        let plain = original("Y02");
        assert_eq!(last(), ("Y02".to_owned(), None));

        // Two characters, one code, two banks.
        layers::set_bank(&run, "aguest", 3).unwrap();
        layers::set_bank(&run, "bguest", 0).unwrap();
        assert_eq!(super::piece_bank(&run, &ctx, "Y01"), Ok(Some(3)));
        assert_eq!(super::piece_bank(&run, &ctx, "Z01"), Ok(Some(0)));
        assert_eq!(
            super::pose_bank(&run, &theme, "Y01", Some(&banks)),
            Ok(Some(3))
        );
        assert_eq!(
            super::pose_bank(&run, &theme, "Z01", Some(&banks)),
            Ok(Some(0))
        );
        let (his, hers) = (original("Y01"), original("Z01"));
        assert_ne!(his, hers);
        assert_eq!(last(), ("Z01".to_owned(), Some(0)));
        // Neither disturbs the other: asked again, nothing is made.
        let n = asked.lock().unwrap().len();
        assert_eq!((original("Y01"), original("Z01")), (his.clone(), hers));
        assert_eq!(asked.lock().unwrap().len(), n);

        // Y02's original was cut before the bank was said, and no
        // candidate was made from it: it is cut again, in bank 3.
        let again = original("Y02");
        assert_ne!(again, plain);
        assert_eq!(last(), ("Y02".to_owned(), Some(3)));
        // With a candidate made from it, it stays whatever the bank.
        let pic = d.path().join("made.png");
        fs::write(&pic, b"made").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        pose::add_candidate(&run, "Y02", &pic, &made).unwrap();
        layers::set_bank(&run, "aguest", 0).unwrap();
        let n = asked.lock().unwrap().len();
        assert_eq!(original("Y02"), again);
        assert_eq!(asked.lock().unwrap().len(), n);

        // One bank: no bank asked for, as before.
        assert_eq!(super::piece_bank(&run, &ctx, "H01"), Ok(None));
        original("H01");
        assert_eq!(last(), ("H01".to_owned(), None));
        // An approved pose of several banks needs none said.
        assert!(super::piece_bank(&run, &ctx, "H02").is_err());
        pose::add_candidate(&run, "H02", &pic, &made).unwrap();
        pose::approve(&run, "H02", None).unwrap();
        assert_eq!(super::piece_bank(&run, &ctx, "H02"), Ok(None));
    }

    /// GitHub issue 217: a cell of one colour bank (`NAME@K`) is cut in
    /// that bank, approved or not, so `gp theme pose sheet --banks` marks
    /// its column OWN.
    #[test]
    fn a_banked_cell_is_cut_in_its_own_bank() {
        use gp_mcp::{layers, pose};
        let (_d, run, theme, banks) = two_bank_run_and_theme();
        std::fs::write(
            run.join("sheets/sheets.json"),
            super::json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "Y01", "parts": [{"picture": "sprite-guest-1a"}]},
                {"cell": "K01", "parts": [{"picture": "sprite-guest-1b@3"}]},
            ]}]})
            .to_string(),
        )
        .unwrap();
        pose::write(
            &run,
            &pose::Record {
                cell: "K01".into(),
                layers: Some(layers::PoseLayers {
                    character: "aguest".into(),
                    ..layers::PoseLayers::default()
                }),
                ..pose::Record::default()
            },
        )
        .unwrap();
        layers::set_bank(&run, "aguest", 3).unwrap();
        let ctx = super::BankCtx {
            theme: theme.clone(),
            banks: Some(banks.clone()),
        };
        assert_eq!(super::piece_bank(&run, &ctx, "K01"), Ok(Some(3)));
        let pic = run.join("made.png");
        std::fs::write(&pic, b"made").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        pose::add_candidate(&run, "K01", &pic, &made).unwrap();
        pose::approve(&run, "K01", None).unwrap();
        assert_eq!(super::piece_bank(&run, &ctx, "K01"), Ok(Some(3)));
    }

    /// GitHub issue 137: GENERATE of a pose whose picture the board shows
    /// in several colour banks, with no bank said, is refused with the
    /// banks and how to say one, and no call is made.
    #[test]
    fn generate_refuses_a_pose_of_several_banks_with_none_said() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "Y01", "parts": [{"picture": "sprite-guest-1a"}]},
            ]}]})
            .to_string(),
        )
        .unwrap();
        let board = crate::theme_board::sheet_dir(&srv.paths.home, "mosshop");
        fs::create_dir_all(&board).unwrap();
        fs::write(
            board.join(crate::theme_board::SEEN_FILE),
            "[seen]\n\"sprite-guest-1a\" = 4\n\n[banks]\n\"sprite-guest-1a\" = [0, 3]\n",
        )
        .unwrap();
        let (st, v) = post(
            &srv,
            "/api/poses/Y01/generate?look=chalk",
            json!({"prompt": "draw him"}),
        );
        assert_eq!(st, 409, "{v}");
        let said = v.to_string();
        for part in ["colour banks 0, 3,", "--bank K", "No call was made"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(pose::candidates(&run, "Y01").is_empty());
        assert!(!run.join("ledger.jsonl").exists());
    }

    /// The board's banks come from the sheet's names.toml: its `[banks]`
    /// table and any NAME@K it counted; a sheet with neither says nothing.
    #[test]
    fn approve_bank_reads_the_sheets_banks() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(crate::theme_board::SEEN_FILE);
        std::fs::write(
            &f,
            "[seen]\n\"sprite-hero-42\" = 9\n\"sprite-guest-1a@1\" = 2\n\n[first]\n\"sprite-hero-42\" = [0, 19]\n\n[banks]\n\"sprite-hero-42\" = [3]\n\"sprite-guest-1a\" = [0, 3]\n",
        )
        .unwrap();
        let b = super::board_banks(d.path()).unwrap();
        assert_eq!(b["sprite-hero-42"], [3].into());
        assert_eq!(b["sprite-guest-1a"], [0, 1, 3].into());
        std::fs::write(
            &f,
            "[seen]\n\"sprite-hero-42\" = 9\n[first]\n\"sprite-hero-42\" = [0, 19]\n",
        )
        .unwrap();
        assert!(super::board_banks(d.path()).is_none());
    }

    /// A row's name is the person's first four words, lower case.
    #[test]
    fn a_row_is_named_from_the_first_words() {
        assert_eq!(
            super::row_name("The GET READY screen needs work"),
            "the-get-ready-screen"
        );
        assert_eq!(super::row_name("  !! "), "item");
    }

    /// LAND IT on a row marked iterating takes the mark off and sends it to
    /// next to be gated as one patch; a row iterating on the same working
    /// copy waits on it, its mark off too; a row not marked is refused.
    #[test]
    fn land_it_sends_an_iterating_row_to_be_gated_as_one_patch() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("queue.json");
        let copy = json!(["rooftop/themes/night"]);
        write_queue(
            &f,
            &[
                json!({"mechanic": "theme", "status": "in line", "parked": "iterating",
                    "iterating": "the owner tries it", "iterating_on": copy}),
                json!({"mechanic": "tip-money", "status": "in line",
                    "iterating": "the owner tries it", "iterating_on": copy}),
                json!({"mechanic": "jump", "status": "next"}),
            ],
        )
        .unwrap();
        let r = land_it(&f, "rooftop", "theme").unwrap();
        assert_eq!(r["status"], "next");
        assert!(r.get("iterating").is_none() && r.get("parked").is_none());
        let note = r["note"].as_str().unwrap();
        assert!(
            note.contains("one patch (all of rooftop/themes/night) with the work of tip-money"),
            "{note}"
        );
        let q = read_queue(&f);
        assert_eq!(q[1]["status"], "in line");
        assert_eq!(q[1]["waits_on"], "rooftop/theme");
        assert!(q[1].get("iterating").is_none());
        assert!(land_it(&f, "rooftop", "jump").is_err());
        assert!(land_it(&f, "rooftop", "nope").is_err());
    }
    use super::*;
    use crate::mechanic::session::write_queue;
    use crate::test_paths as paths;

    /// An arcade original's stage is read from its RAM as the clip plays:
    /// a made-up set whose loop copies input port 1 into E000, each value
    /// a stage, and the stick pushed on the second of three frames.
    #[test]
    fn an_arcade_clip_spans_the_stages_its_ram_byte_names() {
        let mut o = crate::original::OriginalRuntime::Arcade(
            gp_arcade::protocol::ArcadeRuntime::load(&gp_arcade::testrom::busy()),
        );
        let names: std::collections::HashMap<u8, String> =
            (0..=255u8).map(|v| (v, format!("v{v:02x}"))).collect();
        let mut inputs = gp_evidence::InputLog::new_arcade("test", "CSRLDUT");
        let pushed = gp_evidence::input_log::InputFrame::held(0x3c);
        inputs.frames = vec![
            gp_evidence::input_log::InputFrame::default(),
            pushed,
            gp_evidence::input_log::InputFrame::default(),
        ];
        let seen = stages_on(&mut o, 0xe000, &names, &inputs).unwrap();
        let v = spans_of(&seen);
        assert_eq!(v["spans"], json!(true), "{v}");
        let from: Vec<usize> = seen.iter().map(|(_, f)| *f).collect();
        assert!(from.contains(&2) && from.contains(&3), "{v}");
    }

    /// A corpus clip whose presses name NES buttons comes to an arcade page
    /// as the board's log, the same bits on the same frames, so its LOOK AT
    /// IT plays (it was "an NES input log can't play on an arcade board");
    /// on an NES page it stays an NES log. The arcade page plays a made-up
    /// set's zip.
    #[test]
    fn a_corpus_clip_in_nes_buttons_plays_on_an_arcade_page() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        let game = d.path().join("cab");
        fs::create_dir_all(game.join("inputs")).unwrap();
        fs::write(
            game.join("corpus.toml"),
            "[corpus]\nformat = \"1.0.0\"\nname = \"cab\"\nversion = \"0.1.0\"\nrecipes = \"b3:0\"\n\n\
             [target]\ngame = \"cab\"\nrom = \"00\"\n\n\
             [[clip]]\nid = \"cab.drink.001\"\nname = \"a drink\"\nsource = \"played\"\n\
             start = \"inputs/a.start.presses\"\npresses = \"inputs/a.presses\"\nframes = 10\n",
        )
        .unwrap();
        fs::write(
            game.join("inputs/a.start.presses"),
            "gp-presses 0\nframes 20\na@3-5\n",
        )
        .unwrap();
        fs::write(
            game.join("inputs/a.presses"),
            "gp-presses 0\nframes 10\nleft@2-4\n",
        )
        .unwrap();
        srv.rebuild = Some(super::super::review::Rebuild {
            game,
            module: None,
            follows: false,
            rom: None,
            assets: None,
        });
        let clip = |srv: &Server| {
            let (s, body) = get(srv, "/api/screen/work-clip?id=cab.drink.001");
            assert_eq!(s, 200, "{body}");
            let v: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                (v["start"].as_u64(), v["frames"].as_u64()),
                (Some(20), Some(10)),
                "{v}"
            );
            gp_evidence::InputLog::parse(v["log"].as_str().unwrap()).unwrap()
        };
        let nes = clip(&srv);
        assert!(nes.arcade.is_none());
        // A made-up set's zip, its set known as a games checkout's roms.toml
        // would list it.
        let files = gp_arcade::testrom::known_made_up_set("madeupcab");
        let zip = {
            use std::io::Write as _;
            let mut out = std::io::Cursor::new(Vec::new());
            let mut z = zip::ZipWriter::new(&mut out);
            for (name, bytes) in &files {
                z.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
                    .unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
            out.into_inner()
        };
        srv.rom = Arc::new(zip);
        let arcade = clip(&srv);
        assert_eq!(
            arcade.arcade.as_ref().map(|a| a.system.as_str()),
            Some("madeupcab")
        );
        assert_eq!(arcade.controllers, 1);
        let bits = |l: &gp_evidence::InputLog| -> Vec<u32> {
            l.frames.iter().map(|f| f.buttons_word()).collect()
        };
        assert_eq!(bits(&arcade), bits(&nes));
        assert_eq!(bits(&arcade)[3], 0x01, "a is the coin");
        assert_eq!(bits(&arcade)[22], 0x40, "left is the tap");
    }

    /// A 16KB NROM that loops in place: made up here, no game's bytes.
    fn rom() -> Vec<u8> {
        let mut rom = b"NES\x1a\x01\x01\x00\x00".to_vec();
        rom.resize(16, 0);
        let mut prg = vec![0u8; 0x4000];
        prg[..3].copy_from_slice(&[0x4C, 0x00, 0xC0]);
        prg[0x3FFA..].copy_from_slice(&[0x00, 0xC0, 0x00, 0xC0, 0x00, 0xC0]);
        rom.extend(prg);
        rom.extend(vec![0u8; 0x2000]);
        rom
    }

    /// A corpus clip's sprite runs for the screen page: the first ask starts
    /// the scan off the page's thread and says so; then the runs come, each
    /// with its first and last frame and the missing sprites' boxes. Asked
    /// again it scans no more, and a changed model scans again. A made-up
    /// game and scan, its lines as `gp picture --sprites` writes them.
    #[test]
    fn the_screen_page_gets_a_clips_sprite_runs_with_their_first_frames() {
        use super::super::sprite_runs::{Asked, SpriteRuns};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        let game = d.path().join("rooftop");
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
        fs::write(game.join("inputs/a.presses"), "gp-presses 0\nframes 10\n").unwrap();
        fs::write(game.join(gp_model::MODEL_FILE), "the first model").unwrap();
        srv.rebuild = Some(super::super::review::Rebuild {
            game: game.clone(),
            module: None,
            follows: false,
            rom: None,
            assets: None,
        });
        let scans = Arc::new(AtomicUsize::new(0));
        let n = scans.clone();
        srv.sprite_runs = Arc::new(SpriteRuns::with(Arc::new(
            move |_: &Paths, a: &Asked| -> Result<()> {
                n.fetch_add(1, Ordering::SeqCst);
                assert_eq!(a.id, "rooftop.run.001");
                let line = |f: u64, missing: Value, extra: Value| {
                    json!({"frame": f, "original": [[0x2a, [8, 16, 16, 16]]], "model": [],
                    "missing": missing, "extra": extra})
                    .to_string()
                };
                let lines = [
                    line(1, json!([]), json!([])),
                    line(2, json!([[0x2a, [8, 16, 16, 16]]]), json!([])),
                    line(3, json!([[0x2a, [9, 16, 16, 16]]]), json!([])),
                    line(4, json!([]), json!([["bird", [40, 20, 16, 16]]])),
                    line(6, json!([]), json!([["bird", [42, 20, 16, 16]]])),
                ];
                fs::write(&a.out, lines.join("\n") + "\n")?;
                Ok(())
            },
        )));
        let ask = |srv: &Server| -> Value {
            let (s, body) = get(srv, "/api/screen/sprite-runs?id=rooftop.run.001");
            assert_eq!(s, 200, "{body}");
            serde_json::from_str(&body).unwrap()
        };
        let done = |srv: &Server| -> Value {
            for _ in 0..500 {
                let v = ask(srv);
                if v["state"] != "scanning" {
                    return v;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            panic!("the scan never ended");
        };
        assert_eq!(ask(&srv)["state"], "scanning");
        let v = done(&srv);
        assert_eq!(
            (&v["state"], &v["frames"]),
            (&json!("done"), &json!(5)),
            "{v}"
        );
        let runs = v["runs"].as_array().unwrap();
        let frames: Vec<(u64, u64)> = runs
            .iter()
            .map(|r| (r["from"].as_u64().unwrap(), r["to"].as_u64().unwrap()))
            .collect();
        assert_eq!(frames, [(2, 3), (4, 4), (6, 6)], "{v}");
        assert_eq!(
            runs[0]["missing"],
            json!([{"code": "02a", "box": [8, 16, 16, 16]}])
        );
        assert_eq!(
            runs[0]["boxes"],
            json!([[[8, 16, 16, 16]], [[9, 16, 16, 16]]])
        );
        assert_eq!(runs[1]["extra"][0]["kind"], "bird");
        assert_eq!(runs[1]["missing"], json!([]));
        // Opened again: the runs kept, no second scan.
        assert_eq!(ask(&srv)["runs"], v["runs"]);
        assert_eq!(scans.load(Ordering::SeqCst), 1);
        // Another model version scans again.
        fs::write(game.join(gp_model::MODEL_FILE), "the second model").unwrap();
        assert_eq!(ask(&srv)["state"], "scanning");
        assert_eq!(done(&srv)["state"], "done");
        assert_eq!(scans.load(Ordering::SeqCst), 2);
        assert_eq!(
            get(&srv, "/api/screen/sprite-runs?id=rooftop.nope.001").0,
            404
        );
        assert_eq!(get(&srv, "/api/screen/sprite-runs").0, 400);
    }

    /// GitHub issue 95, landing 3: a pose's reply names the longest
    /// prompt each model the editor offers takes, from gp's own numbers,
    /// so the page disables a model the prompt is too long for.
    #[test]
    fn a_poses_reply_names_each_models_prompt_limit() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let (st, body) = get(&srv, "/api/poses/R01?look=chalk");
        assert_eq!(st, 200, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        let limits = v["limits"].as_object().unwrap();
        assert_eq!(limits.len(), POSE_MODELS.len());
        for m in POSE_MODELS {
            assert_eq!(
                limits[m],
                json!(crate::theme_runway::prompt_limit(m)),
                "{m}"
            );
        }
        assert!(limits["gen4_image"].as_u64().unwrap() < limits["seedream5.5"].as_u64().unwrap());
    }

    /// GitHub issue 140: a pose that was never made has no original, and
    /// the first GET of it makes one: by GENERATE's own keep, where
    /// GENERATE keeps it, with no record, no ledger and nothing a
    /// landing carries. A second GET makes nothing again. The pose's own
    /// reply and the lists' small picture make it too. When it can't be
    /// made the reply says why in words, and the pose is not tried again
    /// at once.
    #[test]
    fn a_pose_never_made_answers_its_original_made_on_the_first_get() {
        use gp_mcp::pose;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("poses")).unwrap();
        let src = d.path().join("pose-run");
        fs::create_dir_all(src.join("poses")).unwrap();

        // No options of an enhance run: the words say so, in the
        // picture's reply and in the pose's own.
        let (st, body) = get(&srv, "/api/poses/Y01/original.png?look=chalk");
        assert_eq!(st, 404, "{body}");
        for part in [
            "Y01: its original can't be cut yet",
            "enhance.json",
            "gp theme generate --enhance",
        ] {
            assert!(body.contains(part), "{part}: {body}");
        }
        let (st, body) = get(&srv, "/api/poses/Y01?look=chalk");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!((st, &v["original"]), (200, &json!(false)), "{v}");
        assert!(
            v["original_why"]
                .as_str()
                .is_some_and(|w| w.contains("can't be cut yet")),
            "{v}"
        );

        // A keeper in place of the ROM: GENERATE's own keep of a piece.
        let piece = d.path().join("piece.png");
        fs::write(&piece, figure([90, 50, 30, 255]).png()).unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let (n, from) = (count.clone(), piece.clone());
        keeper_in_test(
            &run,
            Arc::new(move |run: &Path, cell: &str, _bank: Option<u8>| {
                n.fetch_add(1, Ordering::SeqCst);
                crate::theme_generate::keep_frame(run, cell, &from, 2, None)
                    .map_err(|e| format!("{e:#}"))
            }),
        );
        // Y01 failed a moment ago and is not tried again yet.
        assert_eq!(get(&srv, "/api/poses/Y01/original.png?look=chalk").0, 404);
        assert_eq!(count.load(Ordering::SeqCst), 0);

        let (st, _) = get(&srv, "/api/poses/Y02/original.png?look=chalk");
        assert_eq!(st, 200);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        // Byte for byte what GENERATE's keep makes of the same piece.
        let other = d.path().join("other-run");
        crate::theme_generate::keep_frame(&other, "Y02", &piece, 2, None).unwrap();
        let kept = fs::read(pose::original_path(&run, "Y02")).unwrap();
        assert_eq!(kept, fs::read(pose::original_path(&other, "Y02")).unwrap());
        assert_eq!(
            fs::read(pose::frame_path(&run, "Y02")).unwrap(),
            fs::read(pose::frame_path(&other, "Y02")).unwrap()
        );
        // A second GET reads the file and makes nothing.
        let when = fs::metadata(pose::original_path(&run, "Y02"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(get(&srv, "/api/poses/Y02/original.png?look=chalk").0, 200);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(
            fs::metadata(pose::original_path(&run, "Y02"))
                .unwrap()
                .modified()
                .unwrap(),
            when
        );
        assert_eq!(fs::read(pose::original_path(&run, "Y02")).unwrap(), kept);

        // The pose's own reply makes it, and says its size.
        let (st, body) = get(&srv, "/api/poses/Y03?look=chalk");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(st, 200);
        assert_eq!(
            (&v["original"], &v["size"]),
            (&json!(true), &json!([16, 16]))
        );
        assert!(v.get("original_why").is_none(), "{v}");
        // The lists' small picture makes it too.
        assert_eq!(get(&srv, "/api/poses/Y04/thumb.png?look=chalk").0, 200);
        assert!(pose::original_path(&run, "Y04").is_file());
        assert_eq!(count.load(Ordering::SeqCst), 3);

        // No record, no call's line, and no text of the run written.
        for cell in ["Y02", "Y03", "Y04"] {
            assert!(pose::read(&run, cell).is_none(), "{cell}");
            assert!(pose::candidates(&run, cell).is_empty(), "{cell}");
        }
        assert!(!run.join("ledger.jsonl").exists());
        assert!(!run.join("plan.json").exists());
        assert!(fs::read_dir(src.join("poses")).unwrap().next().is_none());
    }

    /// The pose editor's routes (pose-editor): a pose's original at 4x,
    /// GENERATE refused before the run's first enhance round, APPROVE
    /// locking the picked candidate, and GENERATE refused once it is locked.
    #[test]
    fn the_pose_routes_show_generate_and_approve_a_pose() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        assert_eq!(get(&srv, "/api/poses/R01/original.png?look=chalk").0, 404);
        let (st, v) = post(
            &srv,
            "/api/poses/R01/generate?look=chalk",
            json!({"prompt": "draw him"}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("enhance.json"), "{v}");
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw him",
            refs: vec!["orig".into()],
        };
        let c = pose::add_candidate(&run, "R01", &pic, &made).unwrap();
        fs::write(pose::original_path(&run, "R01"), b"png").unwrap();
        assert_eq!(
            get(&srv, "/api/poses/R01/original.png?look=chalk"),
            (200, "png".into())
        );
        let (st, v) = post(
            &srv,
            "/api/poses/R01/approve?look=chalk",
            json!({"sha256": c.sha256}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["approved"], true);
        assert_eq!(v["picked"], json!(c.sha256));
        let (st, v) = post(
            &srv,
            "/api/poses/R01/generate?look=chalk",
            json!({"prompt": "draw him again"}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("locked"), "{v}");
    }

    /// GitHub issue 109: a pose's figure box is set and cleared from the
    /// page, carried in the pose's reply, used by APPROVE of a candidate
    /// made before it was set (the record's box wins over the kept paste),
    /// and refused once the pose is approved.
    #[test]
    fn a_poses_figure_box_is_set_from_the_page_and_approve_places_by_it() {
        use gp_mcp::pose;
        use gp_theme::pix::Rgba;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("poses").join("R01")).unwrap();
        // The frame as an enhance run kept it: a piece 16 by 48 game pixels
        // (three tiles, an object in the top one, the figure in the middle
        // one), pasted at 8,8 of a 64 by 64 grid, its fit box the box of
        // all its solid pixels, object included.
        let sheet = d.path().join("sheet-01.out.png");
        fs::write(&sheet, Rgba::new(256, 256).png()).unwrap();
        fs::write(
            pose::frame_path(&run, "R01"),
            json!({"size": [16, 48], "paste": {
                "sheet": sheet, "rect": [8, 8, 16, 48], "grid": [64, 64], "fit_to": [8, 8, 16, 32],
            }})
            .to_string(),
        )
        .unwrap();
        // A candidate in the piece's own shape, its figure drawn 3% high:
        // its bottom edge at row 191 of 300 where the original's is 200.
        let mut pic = Rgba::new(100, 300);
        pic.pixels.fill([255, 0, 255, 255]);
        for y in 91..191 {
            for x in 20..80 {
                pic.set(x, y, [20, 60, 200, 255]);
            }
        }
        let f = d.path().join("a.png");
        fs::write(&f, pic.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw him",
            refs: vec!["orig".into()],
        };
        let c = pose::add_candidate(&run, "R01", &f, &made).unwrap();
        let (st, b) = get(&srv, "/api/poses/R01?look=chalk");
        assert_eq!(st, 200);
        let v: Value = serde_json::from_str(&b).unwrap();
        assert!(v.get("figure_box").is_some_and(Value::is_null), "{v}");
        // A box that is no box is refused, and nothing is kept.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": [1, 2]}),
        );
        assert_eq!(st, 400, "{v}");
        let (st, v) = post(&srv, "/api/poses/R01/figure-box?look=chalk", json!({}));
        assert_eq!(st, 400, "{v}");
        let (st, v) = post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": [0, 64, 64, 200]}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("leaves its original"), "{v}");
        // The middle tile of the 64 by 192 original.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": [0, 64, 64, 64]}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["figure_box"], json!([0, 64, 64, 64]));
        // Cleared, and set again.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": null}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["figure_box"], Value::Null);
        assert_eq!(pose::read(&run, "R01").unwrap().figure_box, None);
        post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": [0, 64, 64, 64]}),
        );
        // APPROVE of the candidate made before the box: no new call, and
        // its figure stands on the box's bottom row. The box is rows 24 to
        // 40 of the grid, 96 to 160 of the sheet at 4 pixels a grid pixel.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/approve?look=chalk",
            json!({"sha256": c.sha256}),
        );
        assert_eq!(st, 200, "{v}");
        let s = Rgba::load(&sheet).unwrap();
        let lowest = (0..256)
            .rev()
            .find(|&y| (0..256).any(|x| s.get(x, y) == [20, 60, 200, 255]));
        assert_eq!(lowest, Some(159), "the figure's bottom row in the sheet");
        // An approved pose is locked: its box changes only after UNLOCK.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/figure-box?look=chalk",
            json!({"box": null}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("approved"), "{v}");
        assert_eq!(
            pose::read(&run, "R01").unwrap().figure_box,
            Some([0, 64, 64, 64])
        );
    }

    /// The row shared-picture-has-one-pose: a pose shows each game picture
    /// it shares with other poses and the pose that owns it, the first in
    /// the sheet.
    #[test]
    fn a_pose_shows_who_owns_its_shared_pictures() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        let cell = |id: &str, pics: &[&str]| {
            json!({
                "cell": id, "slot": "entity.cook", "label": "a pose", "frames": [],
                "frame_names": [], "rect": [0, 0, 32, 32], "body": [0, 0, 32, 32],
                "size": [32, 32], "anchor": "", "baseline": 32, "pose": "",
                "parts": pics.iter().map(|p| json!({"picture": p, "at": [0, 0]})).collect::<Vec<_>>(),
            })
        };
        let sheets = json!({
            "format": crate::theme_sheet::SHEETS_FORMAT, "game": "mosshop", "style": null,
            "key": "#FF00FF", "refs": [], "pictures": [], "code": [],
            "sheets": [{
                "id": "sheet-01", "image": "grid.png", "size": [96, 32], "scale": 1,
                "model": "m", "prompts": {}, "out": "grid.png", "refs": [],
                "cells": [
                    cell("R01", &["sprite-cook-0f", "sprite-cook-10"]),
                    cell("R02", &["sprite-cook-0f", "sprite-cook-11"]),
                    cell("R03", &["sprite-cook-12"]),
                ],
            }],
        });
        fs::write(run.join("sheets/sheets.json"), sheets.to_string()).unwrap();
        pose::write(
            &run,
            &pose::Record {
                cell: "R01".into(),
                approved: true,
                ..pose::Record::default()
            },
        )
        .unwrap();
        let (st, b) = get(&srv, "/api/poses/R02?look=chalk");
        assert_eq!(st, 200, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(
            v["shared_pictures"],
            json!([{"picture": "sprite-cook-0f", "owner": "R01", "owner_approved": true, "poses": ["R01", "R02"]}])
        );
        let (_, b) = get(&srv, "/api/poses/R03?look=chalk");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["shared_pictures"], json!([]));
    }

    /// GitHub issue 106: the pose editor's GENERATE on a look anchor is
    /// refused without `"anchor": true`, naming the poses that follow it,
    /// and keeps none of the words sent; with it the call goes on (here to
    /// the refusal of a run with no enhance round, so no call is made). A
    /// pose that is no anchor needs no such word, and each pose's reply
    /// says which poses follow it.
    #[test]
    fn generate_on_a_look_anchor_is_refused_until_the_person_says_so() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        let (st, v) = post(
            &srv,
            "/api/poses/characters/miner?look=chalk",
            json!({
                "template": "Redraw @orig painted.\n{description}",
                "description": "He is a miner.",
                "look_line": "Match @look's lighting.",
                "look": "R01",
            }),
        );
        assert_eq!(st, 200, "{v}");
        for cell in ["R01", "R02", "R03"] {
            let (st, v) = post(
                &srv,
                &format!("/api/poses/{cell}/line?look=chalk"),
                json!({"character": "miner", "pose_line": "Pose: standing."}),
            );
            assert_eq!(st, 200, "{v}");
        }
        let (_, b) = get(&srv, "/api/poses/R01?look=chalk");
        let shown: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(shown["anchor_of"], json!(["R02", "R03"]));
        let (_, b) = get(&srv, "/api/poses/R02?look=chalk");
        let other: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(other["anchor_of"], json!([]));

        let (st, v) = post(
            &srv,
            "/api/poses/R01/generate?look=chalk",
            json!({"pose_line": "Pose: waving."}),
        );
        assert_eq!(st, 409, "{v}");
        let said = v.to_string();
        assert!(
            said.contains("look anchor") && said.contains("R02, R03") && said.contains("anchor"),
            "{said}"
        );
        assert_eq!(
            pose::read(&run, "R01").unwrap().pose_line,
            "Pose: standing.",
            "a refused GENERATE kept its words"
        );
        assert!(!making_path(&run, "R01").exists());

        // With the person's word the anchor rule lets it by.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/generate?look=chalk",
            json!({"pose_line": "Pose: waving.", "anchor": true}),
        );
        assert_eq!(st, 409, "{v}");
        let said = v.to_string();
        assert!(
            said.contains("enhance.json") && !said.contains("look anchor"),
            "{said}"
        );
        // A follower's GENERATE asks for no such word.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/generate?look=chalk",
            json!({"pose_line": "Pose: digging."}),
        );
        assert_eq!(st, 409, "{v}");
        let said = v.to_string();
        assert!(
            said.contains("enhance.json") && !said.contains("look anchor"),
            "{said}"
        );
    }

    /// A character's poses (character-description-in-every-pose): two poses
    /// of one character send prompts the same but for their pose line, a
    /// new description changes both, the look anchor goes with every pose
    /// but its own, and a whole prompt that drops the description is
    /// refused.
    #[test]
    fn a_characters_poses_share_every_word_but_their_pose_line() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let (st, v) = post(
            &srv,
            "/api/poses/characters/miner?look=chalk",
            json!({
                "template": "@orig is 8-bit art; redraw it painted.\n{description}\nKeep @orig's proportions.",
                "description": "He is a miner: a yellow helmet, a grey beard, red cheeks.",
                "look_line": "Match @look's lighting.",
                "look": "R01",
            }),
        );
        assert_eq!(st, 200, "{v}");
        for (cell, line) in [("R01", "Pose: standing."), ("R02", "Pose: digging.")] {
            let (st, v) = post(
                &srv,
                &format!("/api/poses/{cell}/line?look=chalk"),
                json!({"character": "miner", "pose_line": line}),
            );
            assert_eq!(st, 200, "{v}");
        }
        let prompt = |cell: &str| -> String {
            let (_, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            let v: Value = serde_json::from_str(&b).unwrap();
            v["prompt"].as_str().unwrap().to_owned()
        };
        let (one, two) = (prompt("R01"), prompt("R02"));
        assert_eq!(
            one,
            "@orig is 8-bit art; redraw it painted.\nHe is a miner: a yellow helmet, a grey beard, red cheeks.\nKeep @orig's proportions.\nPose: standing."
        );
        // The same words, but for the pose line and the @look line the
        // anchor doesn't send.
        assert_eq!(
            two,
            one.replace("Pose: standing.", "Match @look's lighting.\nPose: digging.")
        );
        // What the call sends is the same prompt.
        let run = gp_mcp::pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        assert_eq!(gp_mcp::pose::next_prompt(&run, "R02").unwrap(), two);

        // One new description, both poses.
        let (st, v) = post(
            &srv,
            "/api/poses/characters/miner?look=chalk",
            json!({"description": "He is a miner: a blue helmet, a grey beard, red cheeks."}),
        );
        assert_eq!(st, 200, "{v}");
        for (cell, was) in [("R01", &one), ("R02", &two)] {
            assert_eq!(
                prompt(cell),
                was.replace("a yellow helmet", "a blue helmet"),
                "{cell}"
            );
        }
        // A whole prompt that drops the description is refused, and the
        // pose keeps its words.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/generate?look=chalk",
            json!({"prompt": "@orig is 8-bit art; redraw it painted.\nHe is a miner.\nKeep @orig's proportions.\nMatch @look's lighting.\nPose: digging."}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("drops a line"), "{v}");
        assert!(prompt("R02").contains("a blue helmet"));
        // One that keeps it takes its other lines as the pose line.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/generate?look=chalk",
            json!({"prompt": prompt("R02").replace("Pose: digging.", "Pose: digging, angry.")}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("enhance.json"), "{v}");
        assert_eq!(
            gp_mcp::pose::read(&run, "R02").unwrap().pose_line,
            "Pose: digging, angry."
        );
    }

    /// A made-up theme's run for the pose tests: R01 with a picked result
    /// and its original kept, R02 another pose of the same figure, drawn
    /// from four parts whose top right is its top left flipped, and a face
    /// picture in the run's refs. With `enhance`, the options of a first
    /// enhance round are kept, so a pose's references are known.
    fn pose_run(srv: &Server, d: &Path, enhance: bool) -> PathBuf {
        use gp_mcp::pose;
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::create_dir_all(run.join("refs")).unwrap();
        let sheets = json!({"sheets": [{"id": "sheet-01", "cells": [
            {"cell": "R01", "slot": "entity.baker", "label": "baker", "pose": "stands, arms down"},
            {"cell": "R02", "slot": "entity.baker", "label": "baker", "pose": "kneads the dough",
             "size": [64, 64], "parts": [
                {"picture": "sprite-baker-01", "at": [0, 0]},
                {"picture": "sprite-baker-01", "at": [32, 0], "flip": true},
                {"picture": "sprite-baker-02", "at": [0, 32]},
                {"picture": "sprite-baker-03", "at": [32, 32]},
            ]},
        ]}]});
        fs::write(run.join("sheets/sheets.json"), sheets.to_string()).unwrap();
        fs::write(run.join("refs/baker-head.png"), b"png").unwrap();
        let pic = d.join("a.png");
        fs::write(&pic, b"first").unwrap();
        let made = |prompt: &'static str| pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt,
            refs: vec!["orig".into()],
        };
        pose::add_candidate(
            &run,
            "R01",
            &pic,
            &made("Redraw @orig in chalk. Keep the green ground. Pose and expression, as in @orig: stands, arms down."),
        )
        .unwrap();
        fs::write(pose::original_path(&run, "R01"), b"png").unwrap();
        if enhance {
            #[derive(clap::Parser)]
            struct Cli {
                #[command(flatten)]
                a: crate::theme_generate::GenerateArgs,
            }
            let a = <Cli as clap::Parser>::parse_from([
                "gp",
                "mosshop",
                "--style",
                "chalk",
                "--enhance",
                "--silhouette",
            ])
            .a;
            fs::write(
                crate::theme_generate::enhance_args_path(&run),
                serde_json::to_string(&a).unwrap(),
            )
            .unwrap();
        }
        run
    }

    /// GitHub issue 141: the pose editor on a linked run. The run's text
    /// is in the theme's source and its pictures in the home, before and
    /// after the page shows a pose, sets its words and approves it: the
    /// home holds no file that is the source's and the source none that
    /// is the home's.
    #[test]
    fn the_pose_editor_on_a_linked_run_writes_its_text_in_the_source() {
        use gp_mcp::pose;
        fn below(dir: &Path, rel: &str, out: &mut Vec<String>) {
            for e in fs::read_dir(dir.join(rel)).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let r = if rel.is_empty() {
                    n
                } else {
                    format!("{rel}/{n}")
                };
                if e.path().is_dir() {
                    below(dir, &r, out);
                } else {
                    out.push(r);
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        let source = d.path().join("source/pose-run");
        pose::link_source(&run, &source).unwrap();
        fs::create_dir_all(run.join("sheets")).unwrap();
        let sheets = json!({"sheets": [{"id": "sheet-01", "cells": [
            {"cell": "R01", "slot": "entity.baker", "label": "baker", "pose": "stands, arms down"},
            {"cell": "R02", "slot": "entity.baker", "label": "baker", "pose": "kneads the dough"},
        ]}]});
        fs::write(
            pose::real(&run.join("sheets/sheets.json")),
            sheets.to_string(),
        )
        .unwrap();
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Redraw @orig in chalk. Pose and expression, as in @orig: stands, arms down.",
            refs: vec!["orig".into()],
        };
        let c = pose::add_candidate(&run, "R01", &pic, &made).unwrap();
        fs::write(pose::original_path(&run, "R01"), b"png").unwrap();
        let check = |when: &str| {
            let (mut home, mut src) = (Vec::new(), Vec::new());
            below(&run, "", &mut home);
            below(&source, "", &mut src);
            for rel in &home {
                assert!(
                    !pose::committed(rel),
                    "{when}: the home holds {rel}, which is the source's"
                );
            }
            for rel in &src {
                assert!(
                    pose::committed(rel),
                    "{when}: the source holds {rel}, which is the home's"
                );
            }
        };
        check("made");
        // The page lists the poses and shows one.
        let (st, text) = get(&srv, "/api/poses?look=chalk");
        assert_eq!(st, 200, "{text}");
        assert!(text.contains("R01") && text.contains("R02"), "{text}");
        let (st, text) = get(&srv, "/api/poses/R01?look=chalk");
        assert_eq!(st, 200, "{text}");
        assert!(text.contains(&c.sha256), "{text}");
        assert_eq!(
            get(&srv, "/api/poses/R01/original.png?look=chalk"),
            (200, "png".into())
        );
        check("shown");
        // Its words are set, and it is approved.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/prompt?look=chalk",
            json!({"prompt": "Redraw @orig in chalk. Kneads the dough."}),
        );
        assert!(st == 200 || st == 404 || st == 409, "{st} {v}");
        let (st, v) = post(
            &srv,
            "/api/poses/R01/approve?look=chalk",
            json!({"sha256": c.sha256}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["approved"], true);
        check("approved");
        assert!(source.join("poses/R01.toml").is_file());
        assert!(source.join("poses/R01.candidates.jsonl").is_file());
        assert!(pose::read(&run, "R01").unwrap().approved);
        assert!(run.join(format!("poses/R01/{}.png", c.sha256)).is_file());
    }

    /// GitHub issue 113: APPROVE refuses a candidate whose picture a prune
    /// took, the pose stays open, and its reply marks the candidate.
    /// A cell that is a part of its picture is approved in its record
    /// alone: nothing is pasted into its sheet or fitted into the theme,
    /// and the reply says so.
    #[test]
    fn approve_of_a_part_of_a_picture_keeps_the_pick_and_fits_nothing() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let f = run.join("sheets/sheets.json");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        v["sheets"][0]["cells"][0]["pictures"] = json!([["sprite-baker-01"]]);
        v["sheets"][0]["cells"][0]["only"] = json!([[0, 13, 7, 20]]);
        fs::write(&f, v.to_string()).unwrap();
        assert!(is_part(&run, "R01"));
        assert!(!is_part(&run, "R02"));
        let c = pose::candidates(&run, "R01").remove(0);
        let into = d.path().join("into");
        fs::create_dir_all(into.join("theme")).unwrap();
        fs::write(into.join("theme/art.txt"), "gp-art 1\n").unwrap();
        let sheets_before = fs::read_dir(run.join("sheets")).unwrap().count();
        let (got, not_written) =
            pose_approve(&run, "R01", Some(&c.sha256), Some(&into), None, None).unwrap();
        assert!(not_written.is_empty());
        assert_eq!(got["part"], true);
        let note = got["note"].as_str().unwrap();
        assert!(note.contains("nothing was fitted into the theme"), "{note}");
        assert!(note.contains(&format!("pose:R01@{}", c.sha256)), "{note}");
        assert!(pose::approved(&run, "R01"));
        assert_eq!(pose::read(&run, "R01").unwrap().picked, c.sha256);
        assert_eq!(
            fs::read_to_string(into.join("theme/art.txt")).unwrap(),
            "gp-art 1\n"
        );
        assert_eq!(fs::read_dir(into.join("theme")).unwrap().count(), 1);
        assert_eq!(
            fs::read_dir(run.join("sheets")).unwrap().count(),
            sheets_before
        );
    }

    #[test]
    fn approve_refuses_a_candidate_whose_picture_was_pruned() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), false);
        let c = pose::candidates(&run, "R01").remove(0);
        let f = run.join("poses/R01.candidates.jsonl");
        let mut line: Value = serde_json::from_str(fs::read_to_string(&f).unwrap().trim()).unwrap();
        line["pruned"] = json!(true);
        fs::write(&f, format!("{line}\n")).unwrap();
        fs::remove_file(pose::picture(&run, "R01", &c.sha256)).unwrap();
        let e = pose_approve(&run, "R01", Some(&c.sha256), None, None, None).unwrap_err();
        assert!(e.contains("pruned"), "{e}");
        assert!(!pose::approved(&run, "R01"));
        assert_eq!(pose::show(&run, "R01")["candidates"][0]["pruned"], true);
    }

    /// GitHub issue 91, the pose editor's references: each is taken off by
    /// a change that names it alone and leaves the others as kept (a page
    /// open from before can't put a removed one back), a prompt sentence
    /// naming a reference that isn't sent is flagged in the reply, and a
    /// removal can take its sentence with it. The pose also lists its
    /// figure's parts, for the picture of it as the game draws it.
    #[test]
    fn a_poses_references_are_removed_one_by_one_and_a_left_sentence_is_flagged() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let pic = d.path().join("b.png");
        fs::write(&pic, b"second").unwrap();
        let prompt = "Redraw @orig in chalk. Match @look's shading exactly: soft chalk. Give him the face in @face: the same eyes. Keep the green ground.";
        pose::add_candidate(
            &run,
            "R02",
            &pic,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt,
                refs: vec!["orig".into()],
            },
        )
        .unwrap();
        let refs = |v: &Value| -> Vec<String> {
            v["refs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap().to_owned())
                .collect()
        };
        let change = |body: Value| -> Value {
            let (st, v) = post(&srv, "/api/poses/R02/refs?look=chalk", body);
            assert_eq!(st, 200, "{v}");
            v
        };
        // Neither reference is sent yet: both sentences are flagged.
        let (_, b) = get(&srv, "/api/poses/R02?look=chalk");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(refs(&v), ["orig", "outline"]);
        assert_eq!(v["dangling"], json!(["look", "face"]));
        // Its figure's parts, the second flipped.
        assert_eq!(v["parts"].as_array().unwrap().len(), 4);
        assert_eq!(v["parts"][1]["flip"], true);
        assert_eq!(v["part_size"], json!(gp_look::board::SPRITE_SIZE));
        assert_eq!(v["ref_files"], json!(["baker-head.png"]));

        change(json!({"look": "R01"}));
        change(json!({"face": "baker-head.png"}));
        let v = change(json!({"add_pose": "R01"}));
        assert_eq!(refs(&v), ["orig", "outline", "look", "face", "pose_R01"]);
        assert_eq!(v["dangling"], json!([]));
        // The face's control: {face: null}. The face is no longer sent,
        // every other reference is, and its sentence is flagged.
        let v = change(json!({"face": null}));
        assert_eq!(refs(&v), ["orig", "outline", "look", "pose_R01"]);
        assert_eq!(v["dangling"], json!(["face"]));
        assert!(v["prompt"].as_str().unwrap().contains("@face"));
        // The look's, with its sentence.
        let v = change(json!({"look": null, "sentence": true}));
        assert_eq!(refs(&v), ["orig", "outline", "pose_R01"]);
        assert_eq!(
            v["removed_sentences"],
            json!(["Match @look's shading exactly: soft chalk."])
        );
        assert_eq!(
            v["prompt"],
            "Redraw @orig in chalk. Give him the face in @face: the same eyes. Keep the green ground."
        );
        // A page open since before the look was taken off changes another
        // reference: the look and the face stay off.
        let v = change(json!({"outline": false}));
        assert_eq!(refs(&v), ["orig", "pose_R01"]);
        assert!(v.get("look").is_none() && v.get("face").is_none(), "{v}");
        let v = change(json!({"remove_pose": "R01"}));
        assert_eq!(refs(&v), ["orig"]);
        assert_eq!(v["pose_refs"], json!([]));
    }

    /// A look taken off a character's pose stays off: the character's look
    /// anchor doesn't come back in its place.
    #[test]
    fn a_look_taken_off_a_characters_pose_stays_off() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        pose_run(&srv, d.path(), true);
        let (st, v) = post(
            &srv,
            "/api/poses/characters/baker?look=chalk",
            json!({"template": "Redraw @orig in chalk.", "description": "He is a baker.",
                   "look_line": "Match @look's shading.", "look": "R01"}),
        );
        assert_eq!(st, 200, "{v}");
        let (st, v) = post(
            &srv,
            "/api/poses/R02/line?look=chalk",
            json!({"character": "baker", "pose_line": "Pose: kneading."}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["look"], "R01");
        let (_, v) = post(
            &srv,
            "/api/poses/R02/refs?look=chalk",
            json!({"look": null}),
        );
        assert!(v.get("look").is_none(), "{v}");
        assert!(!v["refs"].to_string().contains("look"), "{v}");
        // Another change after it leaves it off.
        let (_, v) = post(
            &srv,
            "/api/poses/R02/refs?look=chalk",
            json!({"outline": true}),
        );
        assert!(v.get("look").is_none(), "{v}");
    }

    /// GitHub issue 91, the prompt: a worker's call for a new pose of a
    /// character with an approved pose is held to the approved prompt but
    /// for its pose sentence, and the person in the pose editor is not:
    /// their GENERATE keeps any words, and those words stay theirs for a
    /// worker's later call.
    #[test]
    fn the_person_may_set_any_pose_prompt_where_a_worker_copies_the_approved_one() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), false);
        pose::approve(&run, "R01", None).unwrap();
        let approved = pose::read(&run, "R01").unwrap().prompt;
        let same = pose::same_character(&run.join("sheets"), "R02");
        assert_eq!(same, ["R01"]);
        // The editor offers the approved prompt with the pose's own sentence.
        let (_, b) = get(&srv, "/api/poses/R02?look=chalk");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["starts_from"], "R01");
        let offered = approved.replace("stands, arms down", "kneads the dough");
        assert_eq!(v["prompt"], json!(offered));
        // A worker's call as gp theme generate makes it: its own added line
        // is refused, named; without it the approved prompt is copied.
        let made = "A template of the run's. Pose and expression, as in @orig: kneads the dough.";
        let e = pose::worker_prompt(
            &run,
            "R02",
            &same,
            made,
            false,
            Some("Each hand is a clamp."),
            true,
        )
        .unwrap_err();
        assert!(e.contains("added: \"Each hand is a clamp.\""), "{e}");
        assert_eq!(
            pose::worker_prompt(&run, "R02", &same, made, false, None, true).unwrap(),
            Some(offered)
        );
        assert_eq!(pose::read(&run, "R02").unwrap().copied_from, "R01");
        // The person's GENERATE with words all their own: kept, and refused
        // only for the run's missing first round, never for the words.
        let mine = "Draw him my way. No sentence of the approved prompt.";
        let (st, v) = post(
            &srv,
            "/api/poses/R02/generate?look=chalk",
            json!({"prompt": mine}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("enhance.json"), "{v}");
        let r = pose::read(&run, "R02").unwrap();
        assert_eq!((r.prompt.as_str(), r.copied_from.as_str()), (mine, ""));
        assert_eq!(r.person_sha256, pose::sha_of(mine));
        // A worker's later call sends the person's words as they are.
        assert_eq!(
            pose::worker_prompt(&run, "R02", &same, made, false, None, true).unwrap(),
            None
        );
        assert_eq!(pose::next_prompt(&run, "R02").unwrap(), mine);
    }

    /// Every script of the page parses (`node --check`). A name declared
    /// twice in pose-editor.js landed on 2026-12-03 and left the pose editor
    /// blank: the modules' own tests never load that file. Skipped where
    /// there is no node.
    #[test]
    fn every_script_of_the_mechanic_page_parses() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic");
        let mut checked = 0;
        let tmp = tempfile::tempdir().unwrap();
        for e in fs::read_dir(&dir).unwrap() {
            let f = e.unwrap().path();
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            if !(name.ends_with(".js") || name.ends_with(".mjs")) {
                continue;
            }
            // Checked as a module, which is how the page loads them: under
            // its .js name node let a name declared twice in one function
            // pass (the second fault of 2026-12-03).
            let as_module = tmp.path().join(format!("{name}.mjs"));
            fs::copy(&f, &as_module).unwrap();
            match std::process::Command::new("node")
                .arg("--check")
                .arg(&as_module)
                .output()
            {
                Ok(o) => {
                    assert!(
                        o.status.success(),
                        "{name}: {}",
                        String::from_utf8_lossy(&o.stderr)
                    );
                    checked += 1;
                }
                Err(_) => {
                    eprintln!("skipped: no node");
                    return;
                }
            }
        }
        assert!(checked > 10, "{checked} scripts found in {}", dir.display());
    }

    /// The pose editor's own modules (mechanic/pose-refs.test.mjs and
    /// mechanic/pose-parts.test.mjs; GitHub issue 91): each reference's
    /// control and the flag for a prompt naming one that isn't sent, and a
    /// pose cut into its parts with a flipped part drawn from its twin
    /// mirrored. The page imports both, so the server gives them. Skipped
    /// where there is no node.
    #[test]
    fn the_pose_editor_removes_each_reference_and_shows_a_pose_by_its_parts() {
        for name in ["pose-refs", "pose-parts", "pose-layers"] {
            let test = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../mechanic")
                .join(format!("{name}.test.mjs"));
            match std::process::Command::new("node")
                .arg("--test")
                .arg(&test)
                .output()
            {
                Ok(o) => assert!(
                    o.status.success(),
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
                Err(_) => eprintln!("skipped: no node"),
            }
            let d = tempfile::tempdir().unwrap();
            let srv = server(d.path());
            fs::write(
                d.path().join(format!("repo/mechanic/{name}.js")),
                "the module",
            )
            .unwrap();
            let (status, _, body) = call(&srv, "GET", &format!("/{name}.js"), None);
            assert_eq!((status, body.as_str()), (200, "the module"));
        }
        // The page imports what the server gives.
        let page = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/pose-editor.js"),
        )
        .unwrap();
        assert!(
            page.contains("\"./pose-refs.js\"")
                && page.contains("\"./pose-parts.js\"")
                && page.contains("\"./pose-layers.js\"")
                && page.contains("\"./pose-remake.js\"")
        );
        // The remake panel's module, whose decisions pose-refs.test.mjs
        // holds, is served as the others are.
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/pose-remake.js"), "the panel").unwrap();
        let (status, _, body) = call(&srv, "GET", "/pose-remake.js", None);
        assert_eq!((status, body.as_str()), (200, "the panel"));
    }

    /// The pending page's module (mechanic/pending.test.mjs; GitHub issue
    /// 240): what it draws of each group of api/pending, and that the page
    /// has its parts. screen.js imports it, so the server gives it, and the
    /// route is reached under `/api/pending`. Skipped where there is no
    /// node.
    #[test]
    fn the_pending_page_draws_each_group_and_is_served() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/pending.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/pending.js"), "the page").unwrap();
        let (status, _, body) = call(&srv, "GET", "/pending.js", None);
        assert_eq!((status, body.as_str()), (200, "the page"));
        let (status, _, body) = call(&srv, "GET", "/api/pending", None);
        assert_eq!(status, 400, "{body}");
        let (status, _, body) = call(&srv, "GET", "/api/pending?look=chalk", None);
        assert_eq!(status, 200, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["groups"], json!([]));
    }

    /// GitHub issue 244: the pose editor's APPROVE (`by: "editor"`) keeps
    /// a verdict line, so the pending list can say who approved again.
    #[test]
    fn approve_from_the_pose_editor_keeps_a_verdict_by_the_editor() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        crate::theme_pending::tests::record(&run, "R03", "baker", None);
        let r1 = crate::theme_pending::tests::made(&run, "R03", 1000);
        let (st, v) = post(
            &srv,
            "/api/poses/R03/approve?look=chalk",
            json!({"sha256": r1, "by": "editor"}),
        );
        assert_eq!(st, 200, "{v}");
        let kept = crate::theme_verdicts::read(&run);
        assert_eq!(
            (
                kept.len(),
                kept[0].cell.as_str(),
                kept[0].pictures[0].round,
                kept[0].by.as_str()
            ),
            (1, "R03", 1, "editor")
        );
    }

    /// APPROVE from the pending page posts to the editor's approve route
    /// with `by: "page"`: a picture no longer a candidate, and a pose
    /// approved meanwhile with another picture, are refused with nothing
    /// changed; a press that goes through is kept in verdicts.jsonl and the
    /// pending list has the pose in its judged strip; SEND BACK keeps the
    /// words for the rounds named and refuses empty words.
    #[test]
    fn approve_from_the_pending_page_refuses_a_stale_picture_and_keeps_the_verdict() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        crate::theme_pending::tests::record(&run, "R01", "baker", None);
        let r1 = crate::theme_pending::tests::made(&run, "R01", 1000);
        let r2 = crate::theme_pending::tests::made(&run, "R01", 2000);
        let url = "/api/poses/R01/approve?look=chalk";
        let (st, v) = post(
            &srv,
            url,
            json!({"sha256": "f".repeat(64), "by": "page", "seen_approved": null}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("no longer one of its candidates"),
            "{v}"
        );
        // Approved meanwhile (in the editor) with R1: the page's R2 press,
        // made when it showed no approval, is refused.
        let (st, _) = post(&srv, url, json!({"sha256": r1}));
        assert_eq!(st, 200);
        assert!(
            crate::theme_verdicts::read(&run).is_empty(),
            "the editor's press keeps no verdict"
        );
        let (st, v) = post(
            &srv,
            url,
            json!({"sha256": r2, "by": "page", "seen_approved": null}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("approved meanwhile with another picture (R1)"),
            "{v}"
        );
        assert_eq!(
            pose::read(&run, "R01").unwrap().picked,
            r1,
            "nothing changed"
        );
        // The page that saw R1 approved takes R2 (a remake).
        let (st, v) = post(
            &srv,
            url,
            json!({"sha256": r2, "by": "page", "seen_approved": r1}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["picked"], json!(r2));
        assert_eq!(v["verdict"]["kind"], "approved");
        let kept = crate::theme_verdicts::read(&run);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            (
                kept[0].cell.as_str(),
                kept[0].pictures[0].round,
                kept[0].by.as_str()
            ),
            ("R01", 2, "page")
        );
        let (st, body) = get(&srv, "/api/pending?look=chalk");
        assert_eq!(st, 200);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["groups"][0]["judged"][0]["label"], "R01 R2");
        assert_eq!(v["groups"][0]["poses"], json!([]));

        // SEND BACK.
        crate::theme_pending::tests::record(&run, "R02", "baker", None);
        let s1 = crate::theme_pending::tests::made(&run, "R02", 1000);
        let back = "/api/pending/sent-back?look=chalk";
        let (st, v) = post(
            &srv,
            back,
            json!({"cell": "R02", "sha256s": [s1], "words": "  "}),
        );
        assert_eq!(st, 409, "{v}");
        let (st, v) = post(
            &srv,
            back,
            json!({"cell": "R02", "sha256s": ["f".repeat(64)], "words": "no"}),
        );
        assert_eq!(st, 409, "{v}");
        let (st, v) = post(
            &srv,
            back,
            json!({"cell": "R02", "sha256s": [s1], "words": "his hat"}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["verdict"]["kind"], "sent_back");
        let (_, body) = get(&srv, "/api/pending?look=chalk");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            v["groups"][0]["poses"][0]["items"][0]["sent_back"]["words"],
            "his hat"
        );
        assert_eq!(v["counts"]["sent_back"], 1);
    }

    /// A server over a temp home with the session `walk` open and a quest
    /// log, its page in `page/` and no player built.
    /// A made-up run whose prompts are in layers (GitHub issue 95): two
    /// poses of a baker and one of a cat, each record holding its own parts
    /// under `[layers]`, R01 approved on a picture made with the words the
    /// layers hold now.
    fn layered_run(srv: &Server, d: &Path) -> PathBuf {
        use gp_mcp::{layers, pose};
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        let sheets = json!({"sheets": [{"id": "sheet-01", "cells": [
            {"cell": "R01", "slot": "entity.baker", "label": "baker", "pose": "stands, arms down"},
            {"cell": "R02", "slot": "entity.baker", "label": "baker", "pose": "kneads the dough"},
            {"cell": "S01", "slot": "entity.cat", "label": "cat", "pose": "sleeps"},
        ]}]});
        fs::write(run.join("sheets/sheets.json"), sheets.to_string()).unwrap();
        let mut l = layers::Layers::default();
        l.theme.global = "@orig is 8-bit art; redraw it in chalk.".into();
        l.theme
            .refs
            .insert("outline".into(), "@outline is his silhouette.".into());
        for (name, words) in [
            ("baker", "He is a baker: a tall white hat, a blue apron."),
            ("cat", "It is a cat: grey, curled up."),
        ] {
            l.characters.insert(
                name.into(),
                layers::Words {
                    name: name.into(),
                    description: words.into(),
                    look_features: String::new(),
                    bank: None,
                    ground: String::new(),
                    look: String::new(),
                    look_form: String::new(),
                },
            );
        }
        l.scenes.insert(
            "bakery".into(),
            layers::Scene {
                name: "bakery".into(),
                proportions: "Keep @orig's proportions.".into(),
                only: "Only him in the picture.".into(),
            },
        );
        layers::write(&run, &l).unwrap();
        for (cell, character, words) in [
            ("R01", "baker", "Pose and expression, as in @orig: stands."),
            ("R02", "baker", "Pose and expression, as in @orig: kneads."),
            ("S01", "cat", "Pose and expression, as in @orig: sleeps."),
        ] {
            let r = pose::Record {
                cell: cell.into(),
                model: "seedream5.5".into(),
                layers: Some(layers::PoseLayers {
                    scene: "bakery".into(),
                    character: character.into(),
                    pose: words.into(),
                    ..layers::PoseLayers::default()
                }),
                ..pose::Record::default()
            };
            pose::write(&run, &r).unwrap();
        }
        // R01's approved picture, made with the words the layers hold now.
        let made_with = layers::prompt(&run, "R01", &["orig".to_owned()])
            .unwrap()
            .text;
        let pic = d.join("layered.png");
        fs::write(&pic, b"approved picture").unwrap();
        pose::add_candidate(
            &run,
            "R01",
            &pic,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: &made_with,
                refs: vec!["orig".into()],
            },
        )
        .unwrap();
        pose::approve(&run, "R01", None).unwrap();
        run
    }

    /// What a test reads of a run to see that nothing was made: its
    /// candidates and whether any pose has a GENERATE's marker.
    fn nothing_made(run: &Path) -> (usize, bool) {
        use gp_mcp::pose;
        let cands = ["R01", "R02", "S01"]
            .iter()
            .map(|c| pose::candidates(run, c).len())
            .sum();
        let making = ["R01", "R02", "S01"]
            .iter()
            .any(|c| making_path(run, c).exists());
        (cands, making)
    }

    /// GitHub issue 95, landing 5: a character's words saved once change
    /// the prompt of every pose of his, the open one and the approved one
    /// alike, and of no other character's; the save makes no call, adds no
    /// candidate and leaves the approved pose's picture and record words;
    /// the approved pose is listed as made with older words; the PROMPTS
    /// list counts who uses the layer.
    #[test]
    fn saving_a_characters_words_changes_every_open_pose_of_his_and_makes_no_call() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = layered_run(&srv, d.path());
        let pose_of = |cell: &str| -> Value {
            let (st, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            assert_eq!(st, 200, "{b}");
            serde_json::from_str(&b).unwrap()
        };
        let prompt = |cell: &str| pose_of(cell)["prompt"].as_str().unwrap().to_owned();
        let (one, two, cat) = (prompt("R01"), prompt("R02"), prompt("S01"));
        assert_eq!(
            two,
            "@orig is 8-bit art; redraw it in chalk.\nHe is a baker: a tall white hat, a blue apron.\nKeep @orig's proportions.\nPose and expression, as in @orig: kneads.\nOnly him in the picture."
        );
        let before = nothing_made(&run);
        let approved_before = pose::read(&run, "R01").unwrap();

        let (st, b) = get(&srv, "/api/poses/prompts?look=chalk");
        assert_eq!(st, 200, "{b}");
        let list: Value = serde_json::from_str(&b).unwrap();
        let row = |v: &Value, key: &str| -> Value {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == key)
                .unwrap_or_else(|| panic!("no {key} in {v}"))
                .clone()
        };
        assert_eq!(
            row(&list, "character:baker")["used_by"],
            json!(["R01", "R02"])
        );
        assert_eq!(row(&list, "character:baker")["approved"], json!(["R01"]));
        assert_eq!(row(&list, "global")["used_by"].as_array().unwrap().len(), 3);
        assert_eq!(row(&list, "character:baker")["older"], json!([]));

        let (st, v) = post(
            &srv,
            "/api/poses/prompts/save?look=chalk",
            json!({"key": "character:baker", "text": "He is a baker: a tall white hat, a red apron."}),
        );
        assert_eq!(st, 200, "{v}");
        for (cell, was) in [("R01", &one), ("R02", &two)] {
            assert_eq!(
                prompt(cell),
                was.replace("a blue apron", "a red apron"),
                "{cell}"
            );
        }
        assert_eq!(prompt("S01"), cat);
        // No call, no candidate, and the approved pose as it was.
        assert_eq!(nothing_made(&run), before);
        assert_eq!(pose::read(&run, "R01").unwrap(), approved_before);
        // The approved picture was made with the older words, and says so.
        assert_eq!(row(&v, "character:baker")["older"], json!(["R01"]));
        assert_eq!(
            pose_of("R01")["layered"]["older"],
            json!(["character:baker"])
        );
        assert_eq!(pose_of("R02")["layered"]["older"], json!([]));
        // The save is in the layer's history, after the words it replaced.
        let versions = row(&v, "character:baker")["versions"].clone();
        assert_eq!(versions.as_array().unwrap().len(), 2, "{versions}");
        assert_eq!(versions[0]["approved_made_with"], 1);
        assert_eq!(versions[1]["current"], true);

        // Older words brought back are a new version, and the approved
        // pose is no longer behind.
        let old = versions[0]["sha256"].as_str().unwrap();
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/restore?look=chalk",
            json!({"key": "character:baker", "sha256": old}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            row(&v, "character:baker")["versions"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(row(&v, "character:baker")["older"], json!([]));
        assert_eq!(prompt("R02"), two);
        // Refusals say why: no key, an unknown layer, empty global words.
        let (st, _) = post(
            &srv,
            "/api/poses/prompts/save?look=chalk",
            json!({"text": "x"}),
        );
        assert_eq!(st, 400);
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/save?look=chalk",
            json!({"key": "weather", "text": "rain"}),
        );
        assert_eq!(st, 409, "{v}");
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/save?look=chalk",
            json!({"key": "global", "text": "  "}),
        );
        assert_eq!(st, 409, "{v}");
        assert_eq!(nothing_made(&run), before);
        // A theme whose prompts are in no layers has no list.
        let (st, b) = get(&srv, "/api/poses/prompts?look=ink");
        assert_eq!(st, 200, "{b}");
        assert!(serde_json::from_str::<Value>(&b).unwrap()["layers"].is_null());
    }

    /// GitHub issue 95, landing 7: a layer's draft changes no pose's prompt
    /// while it is a draft; tried on one pose it composes that pose's
    /// prompt alone; saved, it is every user's words and the draft is gone.
    /// Keeping or dropping a draft makes no call.
    #[test]
    fn a_draft_tried_on_one_pose_changes_no_other_until_saved() {
        use gp_mcp::layers;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = layered_run(&srv, d.path());
        let pose_of = |cell: &str| -> Value {
            let (_, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            serde_json::from_str(&b).unwrap()
        };
        let prompt = |cell: &str| pose_of(cell)["prompt"].as_str().unwrap().to_owned();
        let (one, two) = (prompt("R01"), prompt("R02"));
        let before = nothing_made(&run);
        let draft = "He is a baker: a tall white hat, a green apron.";
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/draft?look=chalk",
            json!({"key": "character:baker", "text": draft, "cell": "R02"}),
        );
        assert_eq!(st, 200, "{v}");
        let row = v["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == "character:baker")
            .unwrap();
        assert_eq!(row["draft"], draft);
        assert_eq!(row["draft_cell"], "R02");
        assert!(row["text"].as_str().unwrap().contains("a blue apron"));
        // No pose's prompt changed, and each pose of his shows the draft.
        assert_eq!((prompt("R01"), prompt("R02")), (one.clone(), two.clone()));
        assert_eq!(
            pose_of("R02")["layered"]["drafts"]["character:baker"],
            json!({"text": draft, "cell": "R02"})
        );
        assert!(pose_of("S01")["layered"]["drafts"]["character:baker"].is_null());
        // Tried on R02: that call's words have the draft, and still no
        // other pose's do.
        let sent = pose_sent(&run, "R02");
        let tried = layers::prompt_trying(&run, "R02", &sent, "character:baker").unwrap();
        assert_eq!(tried.text, two.replace("a blue apron", "a green apron"));
        assert_eq!(layers::prompt(&run, "R02", &sent).unwrap().text, two);
        assert_eq!(prompt("R01"), one);
        // The cat uses no baker's words: its draft can't be tried there.
        assert!(layers::prompt_trying(&run, "S01", &sent, "character:baker").is_err());
        // A draft that names no layer is refused.
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/draft?look=chalk",
            json!({"key": "weather", "text": "rain"}),
        );
        assert_eq!(st, 409, "{v}");
        // Saved: every pose of his has the words, and the draft is gone.
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/save?look=chalk",
            json!({"key": "character:baker", "text": draft}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(prompt("R01"), one.replace("a blue apron", "a green apron"));
        assert_eq!(prompt("R02"), two.replace("a blue apron", "a green apron"));
        assert!(layers::drafts(&run).is_empty());
        // Another draft, dropped: nothing changes.
        let (st, _) = post(
            &srv,
            "/api/poses/prompts/draft?look=chalk",
            json!({"key": "global", "text": "Redraw @orig in ink."}),
        );
        assert_eq!(st, 200);
        let (st, v) = post(
            &srv,
            "/api/poses/prompts/draft?look=chalk",
            json!({"key": "global", "text": null}),
        );
        assert_eq!(st, 200, "{v}");
        assert!(layers::drafts(&run).is_empty());
        assert!(prompt("R02").starts_with("@orig is 8-bit art; redraw it in chalk."));
        assert_eq!(nothing_made(&run), before);
    }

    /// GitHub issue 95, landing 8: a pose switches a shared part off for
    /// itself, words one for itself, and keeps a layer's draft for itself
    /// alone; the other poses and the layers stay as they are, an approved
    /// pose's own parts are locked, and none of it makes a call.
    #[test]
    fn a_pose_can_switch_off_a_shared_part_for_itself_from_the_page() {
        use gp_mcp::layers;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = layered_run(&srv, d.path());
        let prompt = |cell: &str| -> String {
            let (_, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            serde_json::from_str::<Value>(&b).unwrap()["prompt"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let (one, two, cat) = (prompt("R01"), prompt("R02"), prompt("S01"));
        let before = nothing_made(&run);
        let kept = layers::read(&run).unwrap();
        let (st, v) = post(
            &srv,
            "/api/poses/R02/own?look=chalk",
            json!({"off": ["scene.only"], "extra": "Flour on his hands."}),
        );
        assert_eq!(st, 200, "{v}");
        let now = v["prompt"].as_str().unwrap();
        assert!(!now.contains("Only him in the picture."), "{now}");
        assert!(now.ends_with("Flour on his hands."), "{now}");
        let left: Vec<&str> = v["layered"]["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["why"] == "off")
            .filter_map(|x| x["slot"].as_str())
            .collect();
        assert_eq!(left, ["scene.only"]);
        // Its own wording of the scene's proportions; the pose sentence
        // and the additions given before stay.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/own?look=chalk",
            json!({"replace": {"scene.proportions": "Keep his head large."}}),
        );
        assert_eq!(st, 200, "{v}");
        let now = v["prompt"].as_str().unwrap();
        assert!(now.contains("Keep his head large.") && !now.contains("Keep @orig's proportions."));
        assert!(now.contains("as in @orig: kneads.") && now.ends_with("Flour on his hands."));
        // A layer's draft kept for this pose only.
        let (st, _) = post(
            &srv,
            "/api/poses/prompts/draft?look=chalk",
            json!({"key": "character:baker", "text": "He is a baker with a beard."}),
        );
        assert_eq!(st, 200);
        let (st, v) = post(
            &srv,
            "/api/poses/R02/keep-draft?look=chalk",
            json!({"key": "character:baker"}),
        );
        assert_eq!(st, 200, "{v}");
        assert!(
            v["prompt"]
                .as_str()
                .unwrap()
                .contains("He is a baker with a beard.")
        );
        assert_eq!(
            v["layered"]["replace"]["character"],
            "He is a baker with a beard."
        );
        assert!(layers::drafts(&run).is_empty());
        // No other pose and no layer changed.
        assert_eq!((prompt("R01"), prompt("S01")), (one, cat));
        assert_eq!(layers::read(&run).unwrap(), kept);
        // Back on: the pose sends the shared words again.
        let (st, v) = post(
            &srv,
            "/api/poses/R02/own?look=chalk",
            json!({"off": [], "replace": {}, "extra": ""}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["prompt"].as_str().unwrap(), two);
        // Refused: a slot that is the pose's own, a scene the theme doesn't
        // keep, an approved pose, a draft that isn't there.
        for (cell, body) in [
            ("R02", json!({"off": ["pose"]})),
            ("R02", json!({"scene": "cellar"})),
            ("R01", json!({"extra": "A new hat."})),
        ] {
            let (st, v) = post(&srv, &format!("/api/poses/{cell}/own?look=chalk"), body);
            assert_eq!(st, 409, "{cell}: {v}");
        }
        let (st, v) = post(
            &srv,
            "/api/poses/R02/keep-draft?look=chalk",
            json!({"key": "global"}),
        );
        assert_eq!(st, 409, "{v}");
        assert_eq!(nothing_made(&run), before);
    }

    /// GitHub issue 125: a row queued asking you with a clip, a plain
    /// sentence and no say is in the reply YOUR TURN reads, its sentence
    /// the question in its talk as `gp mechanic say` writes one; a row
    /// queued with another status is as before, in no session and not in
    /// the reply.
    #[test]
    fn a_row_queued_asking_with_a_clip_is_in_the_reply_your_turn_reads() {
        use crate::mechanic::{MechanicCmd, RowChange, queue, run};
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let p = &srv.paths;
        let listed = |m: &str| -> Option<Value> {
            let (st, body) = get(&srv, "/api/screen/clips");
            assert_eq!(st, 200, "{body}");
            let v: Value = serde_json::from_str(&body).unwrap();
            v["mechanics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["mechanic"] == json!(m))
                .cloned()
        };
        let row = |m: &str| -> Value {
            read_queue(&srv.queue_file().unwrap())
                .into_iter()
                .find(|r| r["mechanic"] == json!(m))
                .unwrap()
        };
        let clip = json!({"mechanic": "walk", "n": 1, "from": 10, "to": 40, "look": "game"});
        let words = "Does the grab at the ledge look right to you?";
        let asking = RowChange {
            status: Some("asking you"),
            note: Some("the grab's frames are drawn from the clip"),
            plain: Some(words),
            clip: Some(&clip),
            measure_needed: Some("the person's yes on the look"),
            ..RowChange::blank()
        };
        let o = queue(p, "mosshop", Some("ledge-grab"), &asking).unwrap();
        assert!(o.text.contains("\nasked: "), "{}", o.text);
        assert_eq!(o.json["asked_turn"], 1);
        let l = listed("ledge-grab").expect("the row is listed");
        assert_eq!(l["talk"].as_array().unwrap().len(), 1, "{l}");
        assert_eq!(l["talk"][0]["text"], words);
        assert_eq!(l["talk"][0]["by"], "agent");
        assert_eq!(l["waiting_for"], "player");
        assert_eq!(row("ledge-grab")["status"], "asking you");
        assert_eq!(row("ledge-grab")["clip"], clip);
        // The turn is the one gp mechanic say writes for the same words.
        run(
            &MechanicCmd::Say {
                game: "mosshop".into(),
                mechanic: "fireball-moves".into(),
                text: words.into(),
                choices: vec![],
                show: None,
                frame: None,
                against: None,
                judge: false,
                measure: false,
                decide: String::new(),
                games: None,
                facts: vec![],
            },
            p,
        )
        .unwrap();
        let bare = |mut t: Value| {
            t.as_object_mut().unwrap().remove("at_ms");
            t
        };
        let said = listed("fireball-moves").unwrap()["talk"][0].clone();
        assert_eq!(bare(l["talk"][0].clone()), bare(said));
        // Set asking again: the talk has its question, and gets no other.
        let o = queue(p, "mosshop", Some("ledge-grab"), &asking).unwrap();
        assert!(!o.text.contains("asked:"), "{}", o.text);
        assert_eq!(
            listed("ledge-grab").unwrap()["talk"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // Another status with the same clip and sentence: the row as the
        // call wrote it, no session and no place in the reply.
        let next = RowChange {
            status: Some("next"),
            ..asking
        };
        let o = queue(p, "mosshop", Some("wall-slide"), &next).unwrap();
        assert!(!o.text.contains("asked:"), "{}", o.text);
        assert!(o.json.get("asked_turn").is_none());
        assert!(!Session::exists(p, "mosshop", "wall-slide").unwrap());
        assert!(listed("wall-slide").is_none());
        let r = row("wall-slide");
        assert_eq!((&r["status"], &r["plain"]), (&json!("next"), &json!(words)));
        // Asking with a clip and no sentence: nothing to ask with, and the
        // reply says how to ask.
        let mute = RowChange {
            plain: None,
            ..asking
        };
        let o = queue(p, "mosshop", Some("rope-swing"), &mute).unwrap();
        assert!(
            o.text.contains("gp mechanic say mosshop rope-swing"),
            "{}",
            o.text
        );
        assert!(!Session::exists(p, "mosshop", "rope-swing").unwrap());
        assert!(listed("rope-swing").is_none());
    }

    fn server(d: &Path) -> Server {
        let p = paths(d);
        let repo = d.join("repo");
        fs::create_dir_all(repo.join("mechanic")).unwrap();
        for f in [
            "screen.html",
            "nesplayer.js",
            "style.css",
            "refine.html",
            "refine.js",
        ] {
            fs::write(repo.join("mechanic").join(f), format!("the page's {f}")).unwrap();
        }
        let open = Arc::new(Session::create(&p, "mosshop", "walk", None, "ab").unwrap());
        write_queue(
            &d.join("mechanics/mosshop/queue.json"),
            &[
                json!({"mechanic": "walk", "note": "walking", "status": "agent working"}),
                json!({"mechanic": "fireball-moves", "note": "a fireball", "status": "next"}),
            ],
        )
        .unwrap();
        let mut srv = Server::new(p, "mosshop", &repo, rom(), "ab", 7710);
        srv.wasm = d.join("no-such/gp_play.wasm");
        *srv.session.lock().unwrap() = Some(open.clone());
        srv.open.lock().unwrap().insert("walk".into(), open);
        srv
    }

    fn call(
        srv: &Server,
        method: &str,
        target: &str,
        body: Option<Value>,
    ) -> (u16, String, String) {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let req = Request {
            method: method.into(),
            path: path.into(),
            query: query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            headers: [("host".to_owned(), "127.0.0.1:7710".to_owned())].into(),
            body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
        };
        match handle(srv, &req) {
            Ok(r) => (
                r.status,
                r.content_type.to_owned(),
                String::from_utf8_lossy(&r.body).into_owned(),
            ),
            Err(e) => (500, String::new(), format!("{e:#}")),
        }
    }

    fn get(srv: &Server, target: &str) -> (u16, String) {
        let (s, _, b) = call(srv, "GET", target, None);
        (s, b)
    }

    fn post(srv: &Server, target: &str, body: Value) -> (u16, Value) {
        let (s, _, b) = call(srv, "POST", target, Some(body));
        (s, serde_json::from_str(&b).unwrap_or(json!(b)))
    }

    fn log(frames: &[&str]) -> String {
        let mut s = String::from("gp-input-log 1\ncontrollers 1\n");
        for f in frames {
            s.push_str(&format!("P {f}\n"));
        }
        s
    }

    /// A clip's own set (rom?set=SET): the page's ROM when it is that set,
    /// by id or MAME system; another set not in the ROM folder, or one the
    /// game doesn't have, said in plain words; and a log's set read.
    #[test]
    fn a_clip_plays_on_its_own_set() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        srv.set = "hop".into();
        srv.sets = vec![
            json!({"id": "hop", "system": "mosshop", "sha256": "ab", "here": true}),
            json!({"id": "hopg", "system": "mosshopg", "sha256": "cd", "here": false}),
        ];
        let page = call(&srv, "GET", "/rom", None).2;
        for want in ["hop", "mosshop"] {
            let (s, kind, body) = call(&srv, "GET", &format!("/rom?set={want}"), None);
            assert_eq!(
                (s, kind.as_str()),
                (200, "application/octet-stream"),
                "{want}"
            );
            assert_eq!(body, page, "{want}");
        }
        let (s, body) = get(&srv, "/rom?set=mosshopg");
        assert_eq!(s, 409, "{body}");
        assert!(body.contains("recorded on hopg, which isn't in"), "{body}");
        assert!(body.contains("gp roms add"), "{body}");
        let (s, body) = get(&srv, "/rom?set=other");
        assert_eq!(s, 404, "{body}");
        assert!(
            body.contains("recorded on other, a set mosshop doesn't have"),
            "{body}"
        );
        assert_eq!(
            log_set("gp-arcade-input 0\nsystem rooftop\ncolumns CSRLDUT\n6 .......\n").as_deref(),
            Some("rooftop")
        );
        assert_eq!(log_set(&log(&["........"])), None);
    }

    /// The page's files, the ROM, and the player's absence said plainly as
    /// JSON (the page shows the message instead of compiling it). The
    /// root is the screen page, and so is the older page's address,
    /// /index.html, whose page is gone (docs/mechanic-page.md).
    #[test]
    fn the_page_the_rom_and_a_missing_player() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let (s, kind, body) = call(&srv, "GET", "/", None);
        assert_eq!((s, kind.as_str()), (200, "text/html; charset=utf-8"));
        assert_eq!(body, "the page's screen.html");
        assert_eq!(get(&srv, "/screen.html").1, "the page's screen.html");
        assert_eq!(get(&srv, "/index.html").1, "the page's screen.html");
        assert_eq!(call(&srv, "GET", "/app.js", None).0, 404);
        let (s, kind, _) = call(&srv, "GET", "/rom", None);
        assert_eq!((s, kind.as_str()), (200, "application/octet-stream"));
        let (s, kind, body) = call(&srv, "GET", "/gp_play.wasm", None);
        assert_eq!((s, kind.as_str()), (404, "application/json"));
        assert!(
            body.contains("isn't built: run scripts/web/build-play.sh"),
            "{body}"
        );
        let mut srv = srv;
        srv.wasm = d.path().join("gp_play.wasm");
        fs::write(&srv.wasm, b"\0asm").unwrap();
        let (s, kind, _) = call(&srv, "GET", "/gp_play.wasm", None);
        assert_eq!((s, kind.as_str()), (200, "application/wasm"));
        assert_eq!(get(&srv, "/refine.js").1, "the page's refine.js");
        assert_eq!(get(&srv, "/refine").1, "the page's refine.html");
        // No rule found yet and no refine run: both say so as JSON.
        let rule: serde_json::Value = serde_json::from_str(&get(&srv, "/api/rule").1).unwrap();
        assert_eq!(
            (rule["mechanic"].as_str(), rule["rule"].is_null()),
            (Some("jump"), true)
        );
        let run: serde_json::Value = serde_json::from_str(&get(&srv, "/api/refine").1).unwrap();
        assert_eq!(run["run"], serde_json::Value::Null);
        assert_eq!(get(&srv, "/api/live").1, r#"{"lines":[]}"#);
    }

    /// A report from play (GitHub issue 211) goes in the games checkout
    /// under the theme's records, naming the asset under the pointer; its
    /// row in the home names the same asset and the report, and links to
    /// the frame through a clip of the play up to it. Without a games
    /// checkout there is nowhere to put it.
    #[test]
    fn a_report_from_play_is_a_file_in_the_repo_and_a_row_naming_its_asset() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        let body = json!({"words": "the frog's legs are cut off", "box": [96, 120, 16, 16],
            "pictures": "moss-paper", "view": "side", "side": "model", "frame": 3, "model_frame": 3,
            "under": [{"what": "body", "kind": "frog", "picture": "sprites/frog_0.png"}]});
        let (s, _) = post(&srv, "/api/report", body.clone());
        assert_eq!(s, 404);
        let games = d.path().join("games");
        let game = games.join("mosshop");
        fs::create_dir_all(game.join("themes/moss-paper")).unwrap();
        srv.rebuild = Some(super::super::review::Rebuild {
            game: game.clone(),
            module: None,
            follows: false,
            rom: None,
            assets: None,
        });
        let play = log(&["........", "........", ".......A", "........"]);
        let (_, p) = post(&srv, "/api/paths", json!({"log": play}));
        let mut live = body.clone();
        live["path"] = p["path"].clone();
        live["start"] = json!(1);
        live["inputs"] = json!(log(&["........", ".......A", "........"]));
        let (s, v) = post(&srv, "/api/report", live);
        assert_eq!(s, 200, "{v}");
        assert_eq!(
            v["report"],
            "mosshop/themes/moss-paper-src/reports/001.toml"
        );
        assert_eq!(v["asset"]["picture"], "sprites/frog_0.png");
        let row = v["row"].as_str().unwrap().to_owned();
        assert_eq!(row, "report-frog-0");
        let t = fs::read_to_string(game.join("themes/moss-paper-src/reports/001.toml")).unwrap();
        assert!(t.contains("the frog's legs are cut off"), "{t}");
        assert!(t.contains("state = \"open\""), "{t}");
        let q = read_queue(&d.path().join("mechanics/mosshop/queue.json"));
        let r = q.iter().find(|r| r["mechanic"] == json!(row)).unwrap();
        assert_eq!(r["status"], "next");
        assert_eq!(
            r["report"],
            "mosshop/themes/moss-paper-src/reports/001.toml"
        );
        assert_eq!(r["asset"]["kind"], "frog");
        assert_eq!(r["clip"], 1, "{r}");
        assert_eq!(r["frames"], "0-2");
        assert!(
            d.path()
                .join(format!("mechanics/mosshop/{row}/clips/001.toml"))
                .is_file()
        );
        // The model alone: its presses from its start, kept under the home.
        let mut solo = body;
        solo["pictures"] = json!("game");
        solo["model_frames"] = json!("gp-frames 1\n00\n01\n");
        let (s, v) = post(&srv, "/api/report", solo);
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["report"], "mosshop/reports/001.toml");
        let kept = v["link"]["play"]["frames"].as_str().unwrap();
        assert_eq!(fs::read_to_string(kept).unwrap(), "gp-frames 1\n00\n01\n");
        let (s, _) = post(&srv, "/api/report", json!({"box": [1, 2, 3, 4]}));
        assert_eq!(s, 400);
    }

    /// A sealed run goes to the sealed store, outside every session, and
    /// is listed and read back only through the sealed routes; the
    /// sealed-run row hears where it is kept.
    #[test]
    fn a_sealed_run_is_kept_apart() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let mut q = read_queue(&d.path().join("mechanics/mosshop/queue.json"));
        q.push(json!({"mechanic": SEALED_ROW, "note": "held out", "status": "next"}));
        write_queue(&d.path().join("mechanics/mosshop/queue.json"), &q).unwrap();
        let play = log(&["........", "........", ".......A"]);
        let (_, v) = post(&srv, "/api/paths", json!({"log": play}));
        let path = v["path"].as_str().unwrap().to_owned();
        let inputs = log(&["R.......", "R......A"]);
        let (s, v) = post(
            &srv,
            "/api/clips",
            json!({"path": path, "start": 3, "inputs": inputs, "note": "a clear", "sealed": true}),
        );
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["sealed"], "sealed/mosshop/sealed-run/clips/001");
        assert!(
            d.path()
                .join("sealed/mosshop/sealed-run/clips/001.toml")
                .is_file()
        );
        assert!(
            !d.path()
                .join("mechanics/mosshop/walk/clips/001.toml")
                .exists()
        );
        let (_, body) = get(&srv, "/api/sealed");
        let runs: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(runs["runs"][0]["id"], "sealed-run-001");
        let (s, full) = get(&srv, "/api/sealed/sealed-run-001.log");
        assert_eq!(s, 200);
        assert_eq!(full.lines().count(), 2 + 5, "{full}");
        let (s, body) = get(&srv, "/api/sealed/sealed-run-001.rebuild.json");
        assert_eq!(s, 409);
        assert!(body.contains("gp sealed"), "{body}");
        let row = Session::open(&srv.paths, "mosshop", SEALED_ROW).unwrap();
        assert_eq!(
            row.turns().unwrap().last().unwrap()["sealed"],
            "sealed/mosshop/sealed-run/clips/001"
        );
    }

    /// The scoring status for REVIEW REBUILD: none yet says so, and a
    /// sealed row is left out.
    #[test]
    fn the_scores_leave_sealed_rows_out() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        assert_eq!(get(&srv, "/api/rebuild/scores").1, r#"{"status":null}"#);
        let f = d.path().join("work/refine/mosshop/status.json");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(
            &f,
            json!({"rows": [{"mechanic": "walk"}, {"mechanic": "sealed-run"}],
                   "clips": [{"mechanic": "sealed-run", "clip": 1}, {"mechanic": "walk", "clip": 1}]})
            .to_string(),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&get(&srv, "/api/rebuild/scores").1).unwrap();
        assert_eq!(v["status"]["rows"], json!([{"mechanic": "walk"}]));
        assert_eq!(
            v["status"]["clips"],
            json!([{"mechanic": "walk", "clip": 1}])
        );
    }

    /// The stage a clip passes through, read from observe.toml's `[level]`.
    #[test]
    fn an_observe_level_names_its_stages() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("observe.toml");
        fs::write(
            &f,
            "[level]\nnames = [[\"0x01\", \"main\"], [\"0x02\", \"m50\"]]\nram = [83]\n",
        )
        .unwrap();
        let (addr, names) = level_key(&f).unwrap();
        assert_eq!(addr, 83);
        assert_eq!(names[&2], "m50");
        assert!(level_key(&d.path().join("none.toml")).is_none());
    }

    /// The rebuild without a games checkout: each route says in words why
    /// there is nothing to play, on an arcade game the same as on the NES
    /// (an arcade game's model plays in the browser too, issue #3).
    #[test]
    fn no_rebuild_says_why() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        for platform in [Platform::Nes, Platform::Arcade] {
            srv.platform = platform;
            for route in ["/api/rebuild/status", "/api/rebuild/profiles"] {
                let (s, body) = get(&srv, route);
                assert_eq!(s, 404, "{route}");
                assert!(body.contains("--games"), "{body}");
                assert!(!body.contains("draws nothing yet"), "{body}");
            }
            let (s, v) = post(&srv, "/api/rebuild/build", json!({}));
            assert_eq!(s, 404, "{v}");
        }
    }

    /// An arcade game's page: the player's absence names the arcade build,
    /// and ON THE MODEL reviews a clip as on the NES (here, with no games
    /// checkout, it says so), its review saying the model is drawn by tile
    /// kind.
    #[test]
    fn an_arcade_page_names_its_player_and_reviews_on_the_model() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        srv.platform = Platform::Arcade;
        srv.wasm = d.path().join("no-such/gp_arcade_play.wasm");
        let (s, body) = get(&srv, "/gp_play.wasm");
        assert_eq!(s, 404);
        assert!(body.contains("build-play.sh --arcade"), "{body}");
        // The rebuild's board sound: the player beside the frame, and the
        // sets gp knows as the lift's sources.toml.
        assert_eq!(get(&srv, "/rebuild/gp_arcade_play.wasm").0, 404);
        fs::create_dir_all(d.path().join("no-such")).unwrap();
        fs::write(&srv.wasm, b"\0asm").unwrap();
        let (s, kind, _) = call(&srv, "GET", "/rebuild/gp_arcade_play.wasm", None);
        assert_eq!((s, kind.as_str()), (200, "application/wasm"));
        let (s, body) = get(&srv, "/rebuild/lift/sources.toml");
        assert_eq!(s, 200);
        assert_eq!(body, gp_arcade::romset::known_roms_toml());
        let play = log(&["........", "........"]);
        let (_, v) = post(&srv, "/api/paths", json!({"log": play}));
        let path = v["path"].as_str().unwrap().to_owned();
        let inputs = log(&["........"]);
        post(
            &srv,
            "/api/clips",
            json!({"path": path, "start": 1, "inputs": inputs, "mechanic": "walk"}),
        );
        for route in ["/api/clips/1/review.json", "/api/clips/1.rebuild.json"] {
            let (s, body) = get(&srv, route);
            assert_eq!(s, 404, "{route}: {body}");
            assert!(body.contains("--games"), "{route}: {body}");
        }
        assert_eq!(srv.art_said(json!({}))["art"], json!(ARCADE_ART));
        // A model that names its board's art isn't drawn by tile kind.
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        let model = "[model]\nschema = \"0.4\"\nname = \"cab\"\ntitle = \"Cab\"\nsource = \"cab\"\n\
                     view = \"side\"\nframe_rate = \"30\"\nsystems = []\n\n\
                     [input]\ndevice = \"arcade\"\n\n[input.actions]\nleft = \"left\"\n\n\
                     [entities.player]\nrole = \"player\"\nsize = [16, 16]\n\n\
                     [entities.player.hitbox]\nx = 0\ny = 0\nw = 16\nh = 16\n";
        std::fs::write(game.join("model.toml"), model).unwrap();
        srv.rebuild = Some(super::super::review::Rebuild {
            game: game.clone(),
            module: None,
            follows: false,
            rom: None,
            assets: None,
        });
        assert!(gp_model::Model::parse(model).is_ok());
        assert_eq!(srv.art_said(json!({}))["art"], json!(ARCADE_ART));
        let board = format!(
            "{model}\n[entities.player.board_sprite]\nslot = \"sprites\"\npicture = {{ number = 1 }}\n"
        );
        assert!(gp_model::Model::parse(&board).is_ok());
        std::fs::write(game.join("model.toml"), board).unwrap();
        assert_eq!(srv.art_said(json!({})), json!({}));
        srv.platform = Platform::Nes;
        assert_eq!(srv.art_said(json!({})), json!({}));
        assert!(wasm_path(Path::new("/r"), Platform::Arcade).ends_with("gp_arcade_play.wasm"));
    }

    /// The screen's routes: the agent's ask as the tool wrote it, the
    /// page's report kept and read back, and a clip's start and length.
    #[test]
    fn the_screen_reads_the_ask_and_keeps_what_the_page_shows() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let (s, body) = get(&srv, "/api/screen");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            (s, v["ask"].clone(), v["shown"].clone()),
            (200, Value::Null, Value::Null)
        );
        let a = gp_mcp::screen::ShowArgs {
            game: "mosshop".into(),
            view: Some("diff".into()),
            ..Default::default()
        };
        gp_mcp::screen::show_at(&srv.paths.home, &a, std::time::Duration::ZERO).unwrap();
        let v: Value = serde_json::from_str(&get(&srv, "/api/screen").1).unwrap();
        assert_eq!(
            (v["ask"]["seq"].clone(), v["ask"]["view"].clone()),
            (json!(1), json!("diff"))
        );
        let (s, r) = post(
            &srv,
            "/api/screen",
            json!({"applied": 1, "view": "diff", "by": "agent", "clip": null}),
        );
        assert_eq!(s, 200, "{r}");
        assert!(r["at_ms"].as_u64().is_some());
        let v: Value = serde_json::from_str(&get(&srv, "/api/screen").1).unwrap();
        assert_eq!(v["shown"]["applied"], 1);
        assert_eq!(post(&srv, "/api/screen", json!([1])).0, 400);
        // A clip's start and length, from the open row's clip.
        let play = log(&["........", "........", ".......A", "........"]);
        let (_, p) = post(&srv, "/api/paths", json!({"log": play}));
        // With the draws the page saw over it, kept beside it.
        let draws = "gp-draws 0\n3 pick 7\n";
        let body = json!({"path": p["path"], "start": 2, "inputs": log(&[".......A", "........"]), "mechanic": "walk", "draws": draws});
        assert_eq!(post(&srv, "/api/clips", body).0, 200);
        let v: Value = serde_json::from_str(&get(&srv, "/api/screen/clip?n=1").1).unwrap();
        assert_eq!(
            (
                v["start"].clone(),
                v["frames"].clone(),
                v["mechanic"].clone(),
                v["draws"].clone()
            ),
            (json!(2), json!(2), json!("walk"), json!(draws))
        );
        assert_eq!(get(&srv, "/api/clips/1.draws?mechanic=walk").1, draws);
        // A script that doesn't read keeps no clip.
        let bad = json!({"path": p["path"], "start": 1, "inputs": log(&["........"]), "mechanic": "walk", "draws": "nope"});
        assert_ne!(post(&srv, "/api/clips", bad).0, 200);
        assert_eq!(get(&srv, "/api/screen/clip?n=2").0, 404);
        assert_eq!(get(&srv, "/api/clips/2.draws?mechanic=walk").0, 404);
        assert_eq!(get(&srv, "/api/screen/clip?n=9").0, 404);
        assert_eq!(get(&srv, "/api/screen/clip").0, 400);
    }

    /// The core loop over HTTP: the play kept as a path, a clip on it handed
    /// to the open row with a note, its full log back, the person's turn,
    /// and the session showing both.
    #[test]
    fn a_clip_and_a_turn_reach_the_session() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let play = log(&["........", "........", ".......A", "........"]);
        let (s, v) = post(&srv, "/api/paths", json!({"log": play, "warm": 2}));
        assert_eq!(s, 200, "{v}");
        let base = v["path"].as_str().unwrap().to_owned();
        assert_eq!(v["frames"], 4);
        // The rest of the play, sent as a tail on the path already kept.
        let (s, v) = post(
            &srv,
            "/api/paths",
            json!({"base": base, "tail": log(&["R.......", "R......A"])}),
        );
        assert_eq!((s, v["frames"].clone()), (200, json!(6)));
        let path = v["path"].as_str().unwrap().to_owned();
        let inputs = log(&["R.......", "R......A"]);
        let body = json!({"path": path, "start": 4, "inputs": inputs, "note": "a hop", "mechanic": "walk"});
        let (s, v) = post(&srv, "/api/clips", body.clone());
        assert_eq!(s, 200, "{v}");
        assert_eq!(
            (v["n"].clone(), v["again"].clone()),
            (json!(1), json!(false))
        );
        // Pressed twice: one clip.
        assert_eq!(post(&srv, "/api/clips", body).1["again"], true);
        let (s, full) = get(&srv, "/api/clips/1.log");
        assert_eq!(s, 200);
        assert_eq!(full.lines().count(), 2 + 6, "{full}");
        assert_eq!(get(&srv, "/api/clips/9.log").0, 404);
        // The plain form: a full log and a start.
        let (s, v) = post(
            &srv,
            "/api/clips",
            json!({"log": play, "start": 1, "note": "plain"}),
        );
        assert_eq!((s, v["n"].clone()), (200, json!(2)));
        let (s, v) = post(
            &srv,
            "/api/talk",
            json!({"text": "a hop", "clips": [1], "mechanic": "walk"}),
        );
        assert_eq!((s, v["turn"].clone()), (200, json!(1)));
        let (_, body) = get(&srv, "/api/session");
        let st: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(st["clips"][0]["note"], "a hop");
        assert_eq!(st["clips"][0]["path"], path.as_str());
        assert_eq!(st["talk"][0]["clips"][0], 1);
        assert_eq!(st["waiting_for"], "agent");
        assert_eq!(st["queue"][0]["status"], "agent working");
        // The idle screen loops the newest clip of the row being worked on,
        // with no measurements.
        let (_, body) = get(&srv, "/api/working");
        let w: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(w["mechanic"], "walk");
        assert_eq!(w["clip"]["n"], 2);
        assert!(w.get("measure").is_none());
        // The state hash comes in the background.
        for _ in 0..200 {
            if st_clip_state(&srv).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(st_clip_state(&srv).map(|h| h.len()), Some(64));
    }

    fn st_clip_state(srv: &Server) -> Option<String> {
        let st = srv.open_session().ok()?.state().ok()?;
        st["clips"][0]["state"].as_str().map(str::to_owned)
    }

    /// A clip names its mechanic: it is filed there (the session made, with
    /// no turn, when new) while another mechanic stays open, and both
    /// requests for it share one session. Picking a row opens it and hands
    /// nothing to the agent; HAND TO THE AGENT does, once.
    #[test]
    fn a_clip_goes_to_the_row_it_names_not_the_open_one() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let f = srv.target(Some("fireball-moves")).unwrap();
        assert!(Arc::ptr_eq(
            &f,
            &srv.target(Some("fireball-moves")).unwrap()
        ));
        assert!(f.dir.ends_with("fireball-moves"));
        assert!(f.turns().unwrap().is_empty());
        assert!(srv.target(None).unwrap().dir.ends_with("walk"));
        assert!(srv.target(Some("not-a-row")).is_err());
        let (s, v) = post(
            &srv,
            "/api/clips",
            json!({"log": log(&["........", ".......A"]), "start": 0, "mechanic": "fireball-moves"}),
        );
        assert_eq!((s, v["mechanic"].clone()), (200, json!("fireball-moves")));
        assert_eq!(srv.open_session().unwrap().clips().unwrap().len(), 0);
        let (s, v) = post(&srv, "/api/pick", json!({"mechanic": "fireball-moves"}));
        assert_eq!((s, v["mechanic"].clone()), (200, json!("fireball-moves")));
        assert!(srv.open_session().unwrap().dir.ends_with("fireball-moves"));
        assert_eq!(current(&srv.paths, "mosshop").unwrap(), "fireball-moves");
        let status = || read_queue(&srv.queue_file().unwrap())[1]["status"].clone();
        let before = status();
        assert_ne!(before, "agent working");
        assert!(f.turns().unwrap().is_empty());
        assert_eq!(post(&srv, "/api/pick", json!({"mechanic": "nope"})).0, 404);
        // HAND TO THE AGENT: the "Let's do" turn, once.
        let (s, v) = post(&srv, "/api/handoff", json!({"mechanic": "fireball-moves"}));
        assert_eq!((s, v["again"].clone()), (200, json!(false)));
        assert_eq!(status(), "agent working");
        assert_eq!(
            f.turns().unwrap()[0]["text"],
            "Let's do fireball-moves: a fireball"
        );
        let (_, v) = post(&srv, "/api/handoff", json!({"mechanic": "fireball-moves"}));
        assert_eq!(v["again"], json!(true));
        assert_eq!(f.turns().unwrap().len(), 1);
        assert_eq!(
            post(&srv, "/api/handoff", json!({"mechanic": "nope"})).0,
            404
        );
    }

    /// A POST from another origin is refused; this server's own origin
    /// and a request with none are let through.
    #[test]
    fn only_the_servers_own_page_writes() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let req = |origin: Option<&str>| Request {
            method: "POST".into(),
            path: "/api/talk".into(),
            headers: [("host".to_owned(), "127.0.0.1:7710".to_owned())]
                .into_iter()
                .chain(origin.map(|o| ("origin".to_owned(), o.to_owned())))
                .collect(),
            body: br#"{"text": "hi"}"#.to_vec(),
            ..Default::default()
        };
        assert_eq!(
            handle(&srv, &req(Some("http://evil.example")))
                .unwrap()
                .status,
            403
        );
        assert_eq!(
            handle(&srv, &req(Some("http://127.0.0.1:7711")))
                .unwrap()
                .status,
            403
        );
        assert_eq!(
            handle(&srv, &req(Some("http://127.0.0.1:7710")))
                .unwrap()
                .status,
            200
        );
        assert_eq!(
            handle(&srv, &req(Some("http://localhost:7710")))
                .unwrap()
                .status,
            200
        );
        assert_eq!(handle(&srv, &req(None)).unwrap().status, 200);
        // The four let through said the same words: one turn.
        assert_eq!(srv.open_session().unwrap().turns().unwrap().len(), 1);
    }

    /// GitHub issue 139: an element's GENERATE and APPROVE are the page's
    /// own writes. A POST from another origin is refused before the
    /// elements' routes are reached, and one from the page reaches them,
    /// where it is asked for its theme.
    #[test]
    fn an_elements_generate_and_approve_come_from_the_servers_own_page_only() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let req = |what: &str, origin: Option<&str>| Request {
            method: "POST".into(),
            path: format!("/api/elements/wall-barrel/{what}"),
            headers: [("host".to_owned(), "127.0.0.1:7710".to_owned())]
                .into_iter()
                .chain(origin.map(|o| ("origin".to_owned(), o.to_owned())))
                .collect(),
            body: br#"{"words": "A barrel."}"#.to_vec(),
            ..Default::default()
        };
        for what in ["generate", "approve"] {
            let r = handle(&srv, &req(what, Some("http://evil.example"))).unwrap();
            assert_eq!(r.status, 403, "{what}");
            assert_eq!(
                String::from_utf8_lossy(&r.body),
                r#"{"error":"only this server's own page writes"}"#
            );
            let r = handle(&srv, &req(what, Some("http://127.0.0.1:7710"))).unwrap();
            assert_eq!(r.status, 400, "{what}");
            assert_eq!(
                String::from_utf8_lossy(&r.body),
                r#"{"error":"say which theme's elements (?look=THEME)"}"#
            );
        }
        let (st, b) = get(&srv, "/api/elements");
        assert_eq!(st, 400, "{b}");
    }

    /// The watch panel's data and a pinned file, from the session the page
    /// names; nothing else in the session folder is served.
    #[test]
    fn the_watch_panel_reads_the_agents_log_pins_and_problems() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let dir = srv.open_session().unwrap().dir.clone();
        super::super::watch::log(&dir, "Measuring the jump").unwrap();
        let pic = d.path().join("sheet.png");
        fs::write(&pic, b"png bytes").unwrap();
        super::super::watch::pin(&dir, &pic, "the sheet", false).unwrap();
        let (status, body) = get(&srv, "/api/watch");
        assert_eq!(status, 200);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["status"]["text"], "Measuring the jump");
        assert_eq!(v["pins"][0]["file"], "001-sheet.png");
        let (status, _, b) = call(&srv, "GET", "/api/watch/files/001-sheet.png", None);
        assert_eq!((status, b.as_str()), (200, "png bytes"));
        assert_eq!(get(&srv, "/api/watch/files/..%2Fsession.toml").0, 404);
        assert_eq!(get(&srv, "/api/watch/files/../session.toml").0, 404);

        // Another topic's log, pins and open problems show too, by topic.
        let other = dir.parent().unwrap().join("emulator");
        super::super::watch::log(&other, "Booting the main Z80").unwrap();
        super::super::watch::pin(&other, &pic, "the bar", false).unwrap();
        let (_, body) = get(&srv, "/api/watch");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert!(
            v["log"]
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["topic"] == "emulator" && l["text"] == "Booting the main Z80"),
            "{v}"
        );
        assert_eq!(v["open"], dir.file_name().unwrap().to_str().unwrap());
        let (status, _, b) = call(
            &srv,
            "GET",
            "/api/watch/files/001-sheet.png?topic=emulator",
            None,
        );
        assert_eq!((status, b.as_str()), (200, "png bytes"));
        assert_eq!(get(&srv, "/api/watch/files/001-sheet.png?topic=..").0, 404);
    }

    /// A review asks for a clip the session has and a games checkout to
    /// play it on; its pictures are only its own.
    #[test]
    fn a_review_needs_the_clip_and_the_game() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        assert_eq!(get(&srv, "/api/clips/9/review.json").0, 404);
        let dir = srv.open_session().unwrap().dir.clone();
        fs::write(dir.join("clips/001.toml"), "start = 0\n").unwrap();
        let (status, body) = get(&srv, "/api/clips/1/review.json");
        assert_eq!(status, 404);
        assert!(body.contains("no games checkout"), "{body}");
        assert_eq!(get(&srv, "/api/clips/1/review/meta.json").0, 404);
        assert_eq!(get(&srv, "/api/clips/1/review/../001.log").0, 404);
    }

    /// A request sent under another name (DNS rebinding: a page elsewhere
    /// pointing its own name at 127.0.0.1) is refused, reads included.
    #[test]
    fn a_request_under_another_host_name_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let req = |host: Option<&str>, path: &str| Request {
            method: "GET".into(),
            path: path.into(),
            headers: host
                .map(|h| [("host".to_owned(), h.to_owned())].into())
                .unwrap_or_default(),
            ..Default::default()
        };
        for path in ["/rom", "/api/session"] {
            for host in [Some("evil.example:7710"), Some("127.0.0.1:7711"), None] {
                assert_eq!(
                    handle(&srv, &req(host, path)).unwrap().status,
                    403,
                    "{host:?} {path}"
                );
            }
            assert_eq!(
                handle(&srv, &req(Some("localhost:7710"), path))
                    .unwrap()
                    .status,
                200
            );
        }
    }

    /// The server listens on this machine only, and answers a real
    /// connection.
    #[test]
    fn the_server_binds_localhost_only() {
        let l = listen(0).unwrap();
        let addr = l.local_addr().unwrap();
        assert!(addr.ip().is_loopback());
        let d = tempfile::tempdir().unwrap();
        let srv = Arc::new(server(d.path()));
        let s = srv.clone();
        std::thread::spawn(move || {
            let (c, _) = l.accept().unwrap();
            let _ = serve_one(&s, &c);
        });
        let mut c = TcpStream::connect(addr).unwrap();
        std::io::Write::write_all(
            &mut c,
            b"GET /api/session HTTP/1.1\r\nHost: 127.0.0.1:7710\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut c, &mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200 OK"), "{out}");
        assert!(out.contains(r#""mechanic":"walk""#), "{out}");
    }

    /// The screen page reads its controls as the public page does: the
    /// public page's controls.js and the shell's key table, and
    /// gp_controls.wasm from beside the player, or its absence in words;
    /// and plays a theme's scenes with the model's scene-play.js.
    #[test]
    fn the_screen_page_gets_the_shared_controls() {
        let d = tempfile::tempdir().unwrap();
        let mut srv = server(d.path());
        let scripts = d.path().join("repo/scripts/web/page");
        fs::create_dir_all(&scripts).unwrap();
        for f in ["controls.js", "shell-keys.js", "scene-play.js"] {
            fs::write(scripts.join(f), format!("the page's {f}")).unwrap();
            let (s, kind, body) = call(&srv, "GET", &format!("/{f}"), None);
            assert_eq!(
                (s, kind.as_str(), body.as_str()),
                (
                    200,
                    "text/javascript; charset=utf-8",
                    format!("the page's {f}").as_str()
                )
            );
        }
        assert_eq!(
            get(&srv, "/input-timeline.js").0,
            404,
            "the old copy is gone"
        );
        // The module beside the player, unless $GP_CONTROLS_WASM names one.
        if std::env::var_os("GP_CONTROLS_WASM").is_some() {
            return;
        }
        srv.wasm = d.path().join("play/gp_arcade_play.wasm");
        let (s, body) = get(&srv, "/gp_controls.wasm");
        assert_eq!(s, 404, "{body}");
        assert!(body.contains("run scripts/web/build-play.sh"), "{body}");
        fs::create_dir_all(d.path().join("play")).unwrap();
        fs::write(d.path().join("play/gp_controls.wasm"), "the module").unwrap();
        let (s, kind, body) = call(&srv, "GET", "/gp_controls.wasm", None);
        assert_eq!(
            (s, kind.as_str(), body.as_str()),
            (200, "application/wasm", "the module")
        );
    }

    /// The screen page's script parses as a module and reads the game's
    /// buttons through controls.js, with no gamepad
    /// code of their own, and the controls' test loads controls.js and the
    /// shell's key table (its cases run on the module where
    /// `$GP_CONTROLS_WASM` names one; the page's release check does).
    /// Skipped where there is no node.
    #[test]
    fn the_pages_scripts_load_on_the_shared_controls() {
        use std::io::Write as _;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        {
            let page = "screen.js";
            let text = fs::read_to_string(root.join("mechanic").join(page)).unwrap();
            assert!(
                text.contains("import { openControls } from \"./controls.js\";"),
                "{page} reads its controls through controls.js"
            );
            for own in [
                "function gamepadBits",
                "function secondPad",
                "function padNow",
            ] {
                assert!(!text.contains(own), "{page} still has {own}");
            }
            let child = std::process::Command::new("node")
                .args(["--input-type=module", "--check"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn();
            let Ok(mut child) = child else {
                eprintln!("skipped: no node");
                return;
            };
            child
                .stdin
                .take()
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
            let o = child.wait_with_output().unwrap();
            assert!(
                o.status.success(),
                "{page}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        }
        let o = std::process::Command::new("node")
            .arg("--test")
            .arg(root.join("scripts/web/page/controls.test.mjs"))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.success(),
            "{out}{}",
            String::from_utf8_lossy(&o.stderr)
        );
        if std::env::var_os("GP_CONTROLS_WASM").is_some_and(|v| !v.is_empty()) {
            assert!(
                out.contains("skipped 0"),
                "a module named, every case runs: {out}"
            );
        }
    }

    /// The demo recorder's check of a recording
    /// (scripts/web/demo-check.test.mjs; GitHub issue 255): missing frames,
    /// a late first picture, a picture standing still, a sound track that
    /// starts late and a silent stretch are each named, and the recording
    /// waits for the page to draw smoothly. And the scene recorder's
    /// (scripts/web/demo-scene.test.mjs; issue 256): the play page it opens
    /// plays scenes, and a scene not started, cut off or played slow is
    /// named. Skipped where there is no node.
    #[test]
    fn the_demo_recorder_says_whether_a_recording_is_whole() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(web.join("demo-check.test.mjs"))
            .arg(web.join("demo-scene.test.mjs"))
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// The wait for the model's frame (mechanic/model-load.test.mjs): its
    /// time limit runs from the preview's last step, and a load that stops
    /// says the step it reached. Skipped where there is no node.
    #[test]
    fn the_page_waits_for_the_model_from_its_last_step() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/model-load.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// A theme's scenes on every page a person plays the model on
    /// (scripts/web/page/scene-modes.test.mjs and scene-play.test.mjs):
    /// the screen page's MODEL ONLY starts them by their rules and shows
    /// their frames, its other modes never do, and every way preview.js
    /// runs and every page that opens it says whether scenes play there.
    /// On 2026-12-08 the screen page, where the owner plays, gave the
    /// module no rules at all and no credits rolled. Skipped where there
    /// is no node.
    #[test]
    fn every_page_a_person_plays_on_plays_a_themes_scenes() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(dir.join("scene-modes.test.mjs"))
            .arg(dir.join("scene-play.test.mjs"))
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// RECORD VIDEO (mechanic/video-record.test.mjs, GitHub issue 257):
    /// the page records what the person sees and hears through the sound
    /// context it keeps, sends the pieces in order, and RECORD says what
    /// it does in MODEL ONLY; the server gives the module and takes the
    /// pieces under the home. Skipped where there is no node.
    #[test]
    fn the_page_records_a_video_of_the_play() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/video-record.js"), "the video").unwrap();
        let (status, _, body) = call(&srv, "GET", "/video-record.js", None);
        assert_eq!((status, body.as_str()), (200, "the video"));
        let (status, _, body) = call(
            &srv,
            "POST",
            "/api/video/done",
            Some(json!({"name": "play-1"})),
        );
        assert_eq!(status, 404, "{body}");
        let test =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/video-record.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// The page's scripts each have a route: a module screen.js
    /// imports that the server doesn't give stops the page's script whole.
    #[test]
    fn the_page_serves_the_model_wait() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/model-load.js"), "the wait").unwrap();
        let (status, _, body) = call(&srv, "GET", "/model-load.js", None);
        assert_eq!((status, body.as_str()), (200, "the wait"));
    }

    /// Point and tell (mechanic/point-tell.test.mjs, GitHub issue 211):
    /// the server gives the module screen.js imports, and its test passes.
    /// Skipped where there is no node.
    #[test]
    fn the_page_serves_point_and_tell() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/point-tell.js"), "the pointer").unwrap();
        let (status, _, body) = call(&srv, "GET", "/point-tell.js", None);
        assert_eq!((status, body.as_str()), (200, "the pointer"));
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/point-tell.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// Another game's card (mechanic/card-game.test.mjs): api/asks lists
    /// every game's cards, and its clip and change play only on its own
    /// game's page, so this page offers no LOOK AT IT for it and links that
    /// page (trouble-the-page-showed-the-person-an-error-2dcde0: the clip
    /// was looked up in this game's corpus, "no such corpus clip"). Skipped
    /// where there is no node.
    #[test]
    fn the_page_offers_a_cards_clip_only_on_its_games_page() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/card-game.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(
            d.path().join("repo/mechanic/card-game.js"),
            "the card's game",
        )
        .unwrap();
        let (status, _, body) = call(&srv, "GET", "/card-game.js", None);
        assert_eq!((status, body.as_str()), (200, "the card's game"));
    }

    /// A card as the page draws it (mechanic/card-draw.test.mjs): the part
    /// of screen.js that draws the cards, run over a stand-in for the
    /// page. A redraw keeps a card's open words box, its words, the cursor
    /// and its open MORE; a second press while an answer is on its way
    /// sends nothing; each control posts its own answer. Skipped where
    /// there is no node.
    #[test]
    fn a_cards_open_box_and_words_survive_the_pages_redraw() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/card-draw.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// A card's answers (mechanic/card-answer.test.mjs): which controls a
    /// card offers and what each posts (YES, NO, KEEP IT AND FIX THIS,
    /// which needs words, and NOT NEEDED ANY MORE), its kind, its question
    /// and what MORE shows; the box on a card has no send of its own, and
    /// its words go only with a button, in the request that answers the
    /// card (GitHub issue 85). Skipped where there is no node.
    #[test]
    fn the_page_sends_a_cards_words_only_with_its_answer() {
        let test =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/card-answer.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(
            d.path().join("repo/mechanic/card-answer.js"),
            "the card's words",
        )
        .unwrap();
        let (status, _, body) = call(&srv, "GET", "/card-answer.js", None);
        assert_eq!((status, body.as_str()), (200, "the card's words"));
    }

    /// A theme being made (mechanic/theme-change.test.mjs): the screen
    /// shows a changed theme once its change has settled, not on each file
    /// a run writes (GitHub issue 90: the model started again every few
    /// seconds through a pose's GENERATE). Skipped where there is no node.
    #[test]
    fn the_page_shows_a_changed_theme_once_it_has_settled() {
        let test =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/theme-change.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        fs::write(d.path().join("repo/mechanic/theme-change.js"), "the settle").unwrap();
        let (status, _, body) = call(&srv, "GET", "/theme-change.js", None);
        assert_eq!((status, body.as_str()), (200, "the settle"));
    }

    /// The model's start (mechanic/reach.test.mjs): a request that can't
    /// reach the server, which moves onto a new build in place, is sent
    /// again once it is back, and a build it lost is asked for again.
    /// Skipped where there is no node.
    #[test]
    fn the_page_waits_for_a_server_moving_onto_a_new_build() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/reach.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// The model beside a clip taken with a lead
    /// (mechanic/clip-model.test.mjs): it starts at the clip's own start,
    /// where gp clip score starts it, and stands there through the lead.
    /// Skipped where there is no node.
    #[test]
    fn a_clips_lead_plays_on_the_original_alone() {
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mechanic/clip-model.test.mjs");
        match std::process::Command::new("node")
            .arg("--test")
            .arg(&test)
            .output()
        {
            Ok(o) => assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(_) => eprintln!("skipped: no node"),
        }
    }

    /// With no mechanic named, the one open last, else the first row not
    /// done.
    #[test]
    fn the_mechanic_to_open() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        assert!(mechanic_to_open(&p, "mosshop", None).is_err());
        write_queue(
            &d.path().join("mechanics/mosshop/queue.json"),
            &[
                json!({"mechanic": "title", "status": "done"}),
                json!({"mechanic": "walk", "status": "next"}),
            ],
        )
        .unwrap();
        assert_eq!(mechanic_to_open(&p, "mosshop", None).unwrap(), "walk");
        Session::create(&p, "mosshop", "jump", None, "ab").unwrap();
        set_current(&p, "mosshop", "jump").unwrap();
        assert_eq!(mechanic_to_open(&p, "mosshop", None).unwrap(), "jump");
        assert_eq!(mechanic_to_open(&p, "mosshop", Some("hop")).unwrap(), "hop");
    }

    /// One page, the screen page only (docs/mechanic-page.md; the owner,
    /// 2026-11-26: "get rid of the older one"): the older page,
    /// mechanic/index.html and mechanic/app.js, is gone, the server serves
    /// no route for it, scripts/web/check-mechanic.mjs drives only the
    /// screen page, and no doc names the older page's files. A failure
    /// lists what came back of the older page.
    #[test]
    fn older_mechanic_page_is_gone() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut left = Vec::new();
        for f in ["mechanic/index.html", "mechanic/app.js"] {
            if root.join(f).exists() {
                left.push(format!("{f} is still in the repo"));
            }
        }
        let server = fs::read_to_string(root.join("crates/gp-cli/src/mechanic/server.rs")).unwrap();
        for route in ["page(\"index.html\"", "page(\"app.js\""] {
            if server.contains(route) {
                left.push(format!("server.rs still serves {route})"));
            }
        }
        let check = fs::read_to_string(root.join("scripts/web/check-mechanic.mjs")).unwrap();
        for older in ["olderPage(", "mechanic/${GAME}/index.html"] {
            if check.contains(older) {
                left.push(format!(
                    "check-mechanic.mjs still drives the older page ({older})"
                ));
            }
        }
        fn docs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    docs(&p, out);
                } else if p.extension().is_some_and(|x| x == "md") {
                    out.push(p);
                }
            }
        }
        let mut files = vec![root.join("README.md")];
        docs(&root.join("docs"), &mut files);
        for f in files {
            let Ok(text) = fs::read_to_string(&f) else {
                continue;
            };
            for name in [
                "mechanic/index.html",
                "mechanic/app.js",
                "mechanic/GAME/index.html",
                "`app.js`",
            ] {
                if text.contains(name) {
                    let at = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
                    left.push(format!("{at} names {name}"));
                }
            }
        }
        assert!(
            left.is_empty(),
            "the older page isn't gone:\n{}",
            left.join("\n")
        );
    }

    /// What scripts/web/check-mechanic.mjs checked on the older page, it
    /// checks on the screen page, each by name: for every one, the check
    /// calls `older("NAME", ...)`, which drives the screen page through it
    /// or says the screen page doesn't have it, and nothing in the check
    /// still waits on row page-check-on-the-screen-page (its skip lines
    /// say they do). That row's measure; a failure lists what is left.
    #[test]
    fn page_check_checks_the_older_pages_list_on_the_screen_page() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let check = fs::read_to_string(root.join("scripts/web/check-mechanic.mjs")).unwrap();
        let mut left = Vec::new();
        if !check.contains("function older(") {
            left.push("check-mechanic.mjs has no older() to run or name them".to_string());
        }
        for name in [
            "a clip recorded and handed off",
            "gp mechanic say",
            "gp mechanic demo",
            "REVIEW REBUILD",
            "FREE PLAY",
            "the agent's log",
            "the picture proposal cards",
            "the sound proposal cards",
            "the sprite proposal cards",
            "What is this?",
            "the old editor's features",
            "the 360 px layout",
            "the no-player message",
            "the arcade run",
            "the ROM set picker",
        ] {
            if !check.contains(&format!("older(\"{name}\"")) {
                left.push(format!("no older(\"{name}\", ...) in check-mechanic.mjs"));
            }
        }
        if check.contains("page-check-on-the-screen-page") {
            left.push(
                "check-mechanic.mjs still leaves something to row page-check-on-the-screen-page"
                    .to_string(),
            );
        }
        assert!(
            left.is_empty(),
            "the page check doesn't check the older page's list on the screen page:\n{}",
            left.join("\n")
        );
    }

    /// GitHub issue 110: a pose sends its own picked picture as `@own` once
    /// the person turns it on, which a pose with no picked picture can't;
    /// the picture goes from where its candidate is kept, is listed with
    /// the pose's references and is taken off by its own change. The
    /// pose's followers are as they were. GitHub issue 114: APPROVE from
    /// the page keeps the recipe with where the picture was pasted.
    /// GitHub issue 115, landing 3: the pose workspace's rail shows which
    /// poses are being made, from the list alone.
    #[test]
    fn the_pose_list_says_which_poses_this_server_is_making_now() {
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let making = || -> Vec<(String, bool)> {
            let (st, b) = get(&srv, "/api/poses?look=chalk");
            assert_eq!(st, 200);
            let v: Value = serde_json::from_str(&b).unwrap();
            v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p["cell"].as_str().unwrap().to_owned(),
                        p["making"].as_bool().expect("each pose says making"),
                    )
                })
                .collect()
        };
        let at = |r01: bool, r02: bool| vec![("R01".to_owned(), r01), ("R02".to_owned(), r02)];
        assert_eq!(making(), at(false, false));
        making_set(&run, "R02", true);
        assert_eq!(making(), at(false, true));
        // A making file left by a server that is gone is not being made.
        making_set(&run, "R02", false);
        fs::create_dir_all(making_path(&run, "R01").parent().unwrap()).unwrap();
        fs::write(making_path(&run, "R01"), r#"{"state":"making"}"#).unwrap();
        assert_eq!(making(), at(false, false));
    }

    /// GitHub issue 115, landing 4: the list says which poses the run
    /// keeps a record of (the rail lists those first), and the list and a
    /// pose's reply name the model the run's own calls go to (the model
    /// ticked for a pose no call has made yet). A run with no enhance
    /// options names none.
    #[test]
    fn the_pose_list_says_which_poses_have_a_record_and_the_runs_model() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let list = || -> Value {
            let (st, b) = get(&srv, "/api/poses?look=chalk");
            assert_eq!(st, 200);
            serde_json::from_str(&b).unwrap()
        };
        let records = |v: &Value| -> Vec<bool> {
            v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["record"].as_bool().expect("each pose says record"))
                .collect()
        };
        // R01 has a candidate and no record yet; R02 has neither.
        let v = list();
        assert_eq!(records(&v), vec![false, false]);
        let model = v["run_model"].as_str().expect("the run's model");
        assert_eq!(model, enhance_args(&run).unwrap().enhance_model);
        assert!(POSE_MODELS.contains(&model), "{model}");
        pose::set_prompt(&run, "R02", "Redraw @orig in chalk.").unwrap();
        assert_eq!(records(&list()), vec![false, true]);
        let (st, b) = get(&srv, "/api/poses/R01?look=chalk");
        assert_eq!(st, 200);
        let one: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(one["run_model"], json!(model));
        // No enhance options: no model to name, and the list still answers.
        fs::remove_file(crate::theme_generate::enhance_args_path(&run)).unwrap();
        assert_eq!(list()["run_model"], json!(""));
    }

    /// GitHub issue 115, landing 5: the list gives the remake panel what
    /// it asks before any call: the model each pose was made with, the
    /// poses that take their look from it, and what the run's newest
    /// picture of each model cost.
    #[test]
    fn the_pose_list_says_each_poses_model_its_followers_and_the_models_credits() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let list = || -> Value {
            let (st, b) = get(&srv, "/api/poses?look=chalk");
            assert_eq!(st, 200);
            serde_json::from_str(&b).unwrap()
        };
        let of = |v: &Value, cell: &str, k: &str| -> Value {
            v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["cell"] == cell)
                .unwrap()[k]
                .clone()
        };
        // R01 has one candidate, of seedream5.5 for 2 credits; R02 none.
        let v = list();
        assert_eq!(of(&v, "R01", "made_with"), json!("seedream5.5"));
        assert_eq!(of(&v, "R02", "made_with"), json!(""));
        assert_eq!(of(&v, "R01", "anchor_of"), json!([]));
        assert_eq!(v["credits"], json!({"seedream5.5": 2}));
        // A later candidate of another model for R01: the last one's model
        // is the pose's, and each model keeps its newest picture's credits.
        let pic = d.path().join("b.png");
        fs::write(&pic, b"second").unwrap();
        let made = pose::Made {
            model: "gpt_image_2",
            credits: 5,
            outline: None,
            prompt: "Redraw @orig in chalk.",
            refs: vec!["orig".into()],
        };
        let second = pose::add_candidate(&run, "R01", &pic, &made).unwrap();
        let v = list();
        assert_eq!(of(&v, "R01", "made_with"), json!("gpt_image_2"));
        assert_eq!(v["credits"], json!({"gpt_image_2": 5, "seedream5.5": 2}));
        // The picked candidate's model comes before the last one's.
        let first = pose::candidates(&run, "R01")[0].sha256.clone();
        assert_ne!(first, second.sha256);
        pose::approve(&run, "R01", Some(&first)).unwrap();
        assert_eq!(of(&list(), "R01", "made_with"), json!("seedream5.5"));
        // R02 takes its look from R01: R01 is a look anchor, of R02.
        fs::write(pose::refs_path(&run, "R02"), r#"{"look":"R01"}"#).unwrap();
        let v = list();
        assert_eq!(of(&v, "R01", "anchor_of"), json!(["R02"]));
        assert_eq!(of(&v, "R02", "anchor_of"), json!([]));
    }

    /// GitHub issue 129: a pose's reply carries the decision that its
    /// approved picture stays (`kept`, the record's table, with whether
    /// it stands, the line recipe-check says it with, what it was decided
    /// against and what moved), and what is built from the pose: the
    /// theme's pictures of it that art.txt draws and the fitted one it
    /// draws through no line, and the element records that take it, the
    /// one that names an earlier picture waiting for a rebuild. The list
    /// marks the kept pose. Nothing is written by a GET.
    #[test]
    fn a_pose_says_its_keep_decision_and_what_is_built_from_it() {
        use gp_mcp::element::{self, Derived, Input, Output, Record, Source};
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), false);
        let show = |cell: &str| -> Value {
            let (st, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            assert_eq!(st, 200, "{b}");
            serde_json::from_str(&b).unwrap()
        };
        let kept_in_list = |cell: &str| -> Value {
            let (st, b) = get(&srv, "/api/poses?look=chalk");
            assert_eq!(st, 200, "{b}");
            let v: Value = serde_json::from_str(&b).unwrap();
            v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["cell"] == cell)
                .unwrap()["kept"]
                .clone()
        };
        // R02 approved, taking its look from R01, which has picked one.
        let pic = d.path().join("knead.png");
        fs::write(&pic, b"kneading").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Redraw @orig in chalk.",
            refs: vec!["orig".into()],
        };
        let c = pose::add_candidate(&run, "R02", &pic, &made).unwrap();
        pose::approve(&run, "R02", Some(&c.sha256)).unwrap();
        let look = pose::candidates(&run, "R01")[0].sha256.clone();
        pose::approve(&run, "R01", Some(&look)).unwrap();
        fs::write(pose::refs_path(&run, "R02"), r#"{"look":"R01"}"#).unwrap();

        // No decision, no theme folder: nothing of either, and why.
        let v = show("R02");
        assert_eq!(v.get("kept"), None, "{v}");
        assert_eq!(v.get("kept_stands"), None);
        assert_eq!(v.get("kept_line"), None);
        assert_eq!(v["built"]["line"], "");
        assert_eq!(v["built"]["waiting"], json!([]));
        assert_eq!(
            v["built"]["notes"],
            json!([
                "the theme's art.txt was not found, so the pictures the theme draws for this pose are not listed",
                "the theme's source folder was not found, so no element record was read"
            ])
        );
        assert_eq!(kept_in_list("R02"), Value::Null);

        // The theme the page shows, named by a row of the quest log: its
        // art.txt draws one of the pose's three pictures through a file
        // of its own and one more through a composed file; the third's
        // fitted file is drawn by no line.
        let theme = d.path().join("shop/themes/chalk/theme");
        fs::create_dir_all(theme.join("art")).unwrap();
        fs::write(theme.join(gp_present::looks::LOOK_FILE), "").unwrap();
        fs::write(
            theme.join("art.txt"),
            "gp-art 1\npic sprite-baker-01 art/sprite-baker-01.png 32 32 0 0\npic sprite-baker-02@3 art/close.png 32 32 0 0\npic sprite-oven-07 art/oven.png 32 32 0 0\n",
        )
        .unwrap();
        for f in ["sprite-baker-01", "sprite-baker-03", "close", "oven"] {
            fs::write(theme.join(format!("art/{f}.png")), f).unwrap();
        }
        write_queue(
            &d.path().join("mechanics/mosshop/queue.json"),
            &[
                json!({"mechanic": "walk", "note": "walking", "status": "agent working",
                "clip": {"look": "chalk", "look_dir": d.path().join("shop/themes/chalk")}}),
            ],
        )
        .unwrap();
        // The source folder beside it: one record built from the pose's
        // picked picture, one from an earlier one, one that reads the
        // pose's fitted file as it was built, and one of another pose.
        let src = d.path().join("shop/themes/chalk-src");
        let earlier = "a".repeat(64);
        let record = |id: &str, from: String, sha: &str| Record {
            id: id.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Derived(Derived {
                inputs: vec![Input {
                    name: "figure".into(),
                    sha256: sha.to_owned(),
                    from,
                }],
            }),
            steps: Vec::new(),
            outputs: vec![Output {
                file: format!("art/{id}.png"),
                from: "figure".into(),
                size: [32, 32],
                sha256: "0".repeat(64),
                feeds: Vec::new(),
            }],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        };
        let part = element::sha_of(b"sprite-baker-03");
        for r in [
            record("poster", format!("pose:R02@{}", c.sha256), &c.sha256),
            record("close", format!("pose:R02@{earlier}"), &earlier),
            record("badge", "theme:art/sprite-baker-03.png".to_owned(), &part),
            record("sign", format!("pose:R01@{look}"), &look),
        ] {
            element::write(&src, &r).unwrap();
        }
        let before = fs::read_to_string(pose::record_path(&run, "R02")).unwrap();
        let v = show("R02");
        let b = &v["built"];
        assert_eq!(
            b["drawn"],
            json!(["art/sprite-baker-01.png", "art/close.png"])
        );
        assert_eq!(b["undrawn"], json!(["art/sprite-baker-03.png"]));
        assert_eq!(b["current"], json!(["badge", "poster"]));
        let waits = format!(
            "close (its input figure names pose R02's earlier picture aaaaaaaaaaaa, not {})",
            &c.sha256[..12]
        );
        assert_eq!(b["waiting"], json!([waits]));
        assert_eq!(b["notes"], json!([]));
        assert_eq!(
            b["line"],
            "BUILT FROM THIS POSE: 3 element records, 1 waits for a rebuild; art.txt draws 2 files for it; 1 fitted file no line draws"
        );
        assert_eq!(
            b["lines"],
            json!([
                "art.txt draws for its game pictures: art/sprite-baker-01.png, art/close.png (element close builds it)",
                "fitted, and drawn by no line of art.txt: art/sprite-baker-03.png",
                "up to date: element badge (art/badge.png)",
                format!(
                    "waits for a rebuild: element close (art/close.png): its input figure names pose R02's earlier picture aaaaaaaaaaaa, not {}",
                    &c.sha256[..12]
                ),
                "up to date: element poster (art/poster.png)",
            ])
        );
        assert_eq!(b["records"][1]["waits"], true);
        assert_eq!(b["records"][1]["files"], json!(["art/close.png"]));
        // The fitted file written again: the record that read it waits.
        fs::write(theme.join("art/sprite-baker-03.png"), b"fitted again").unwrap();
        let b = show("R02")["built"].clone();
        assert_eq!(b["current"], json!(["poster"]));
        assert_eq!(
            b["waiting"][0],
            json!(format!(
                "badge (its input figure reads theme/art/sprite-baker-03.png, which changed since the record was built: recorded {}, now {})",
                &part[..12],
                &element::sha_of(b"fitted again")[..12]
            ))
        );
        assert_eq!(
            b["line"],
            "BUILT FROM THIS POSE: 3 element records, 2 wait for a rebuild; art.txt draws 2 files for it; 1 fitted file no line draws"
        );
        // R01 is taken by its own record alone, and the theme draws none
        // of its pictures.
        let b = show("R01")["built"].clone();
        assert_eq!(b["current"], json!(["sign"]));
        assert_eq!(
            b["line"],
            "BUILT FROM THIS POSE: 1 element record; art.txt draws 0 files for it"
        );

        // Kept as approved: the decision, that it stands, and the line.
        pose::keep(
            &run,
            &["R02".to_owned()],
            "owner",
            "2026-12-02",
            "The approved one reads better.",
            true,
        )
        .unwrap();
        let v = show("R02");
        assert_eq!(v["kept"]["by"], "owner");
        assert_eq!(v["kept"]["at"], "2026-12-02");
        assert_eq!(v["kept"]["why"], "The approved one reads better.");
        assert_eq!(v["kept"]["picture"], json!(c.sha256));
        assert_eq!(v["kept_stands"], true);
        assert_eq!(v["kept_fallen"], json!([]));
        assert_eq!(
            v["kept_line"],
            "kept as approved by decision, by owner on 2026-12-02: The approved one reads better."
        );
        assert_eq!(
            v["kept_against"],
            json!(format!("its look, pose R01 @ {}", &look[..12]))
        );
        assert_eq!(kept_in_list("R02"), "stands");
        assert_eq!(kept_in_list("R01"), Value::Null);
        // The words are recipe-check's.
        let (st, rc) = get(&srv, "/api/poses/recipe-check?look=chalk");
        assert_eq!(st, 200, "{rc}");
        let rc: Value = serde_json::from_str(&rc).unwrap();
        let checked = |rc: &Value, k: &str| -> Value {
            rc["poses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["cell"] == "R02")
                .unwrap()[k]
                .clone()
        };
        assert_eq!(
            v["kept_line"],
            json!(format!(
                "kept as approved by decision, {}",
                checked(&rc, "kept").as_str().unwrap()
            ))
        );

        // The look's pose picks another picture: the decision no longer
        // counts, and the reply says what moved in recipe-check's words.
        let mut r = pose::read(&run, "R01").unwrap();
        r.picked = "b".repeat(64);
        pose::write(&run, &r).unwrap();
        let v = show("R02");
        assert_eq!(v["kept"]["by"], "owner");
        assert_eq!(v["kept_stands"], false);
        let moved = format!(
            "its look, pose R01, has another picked picture than when the decision was made: the decision names {}, now bbbbbbbbbbbb",
            &look[..12]
        );
        assert_eq!(v["kept_fallen"], json!([moved]));
        assert_eq!(
            v["kept_line"],
            json!(format!(
                "a decision to keep its approved picture, by owner on 2026-12-02, no longer counts: {moved}"
            ))
        );
        let (_, rc) = get(&srv, "/api/poses/recipe-check?look=chalk");
        let rc: Value = serde_json::from_str(&rc).unwrap();
        assert_eq!(v["kept_line"], checked(&rc, "kept_fallen"));
        assert_eq!(kept_in_list("R02"), "fallen");
        // The GETs wrote nothing: with the decision taken back the
        // pose's record is byte for byte what it was.
        pose::unkeep(&run, &["R02".to_owned()], true).unwrap();
        assert_eq!(
            fs::read_to_string(pose::record_path(&run, "R02")).unwrap(),
            before
        );
    }

    #[test]
    fn a_pose_sends_its_own_picked_picture_as_own_and_approve_keeps_the_recipe() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), true);
        let refs = |v: &Value| -> Vec<String> {
            v["refs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap().to_owned())
                .collect()
        };
        let pose_of = |cell: &str| -> Value {
            let (st, b) = get(&srv, &format!("/api/poses/{cell}?look=chalk"));
            assert_eq!(st, 200);
            serde_json::from_str(&b).unwrap()
        };
        // R02 takes its look from R01, so R01 is a look anchor.
        fs::write(pose::refs_path(&run, "R02"), r#"{"look":"R01"}"#).unwrap();
        assert_eq!(pose::followers(&run, "R01"), vec!["R02".to_owned()]);
        // R01 has a candidate and none picked: nothing of its own to send.
        let v = pose_of("R01");
        assert_eq!(
            (&v["own_on"], &v["own_can"]),
            (&json!(false), &json!(false))
        );
        let (st, v) = post(&srv, "/api/poses/R01/refs?look=chalk", json!({"own": true}));
        assert_eq!(st, 409, "{v}");
        assert!(v.to_string().contains("@own"), "{v}");
        assert!(!pose::own_on(&run, "R01"));
        // A tag of that name can't be an extra picture's.
        fs::write(run.join("refs/own.png"), b"png").unwrap();
        assert!(extra_file(&run, "own=own.png").is_none());

        // Approved from the page: the record keeps the recipe, with the
        // paste the frame was kept with.
        let sheet = d.path().join("sheet-01.out.png");
        fs::write(&sheet, gp_theme::pix::Rgba::new(64, 64).png()).unwrap();
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        fs::write(
            pose::frame_path(&run, "R01"),
            json!({"size": [16, 16], "paste": {
                "sheet": sheet, "rect": [8, 8, 16, 16], "grid": [64, 64], "fit_to": [8, 8, 16, 16],
            }})
            .to_string(),
        )
        .unwrap();
        let first = pose::candidates(&run, "R01")[0].sha256.clone();
        fs::write(
            pose::picture(&run, "R01", &first),
            gp_theme::pix::Rgba::new(16, 16).png(),
        )
        .unwrap();
        let (st, v) = post(
            &srv,
            "/api/poses/R01/approve?look=chalk",
            json!({"sha256": first}),
        );
        assert_eq!(st, 200, "{v}");
        let a = pose::read(&run, "R01")
            .unwrap()
            .approved_recipe
            .expect("the page's APPROVE keeps the recipe");
        assert_eq!(a.candidate, first);
        let p = a.paste.get().expect("the paste is kept");
        assert_eq!((p.rect, p.fit_to), ([8, 8, 16, 16], Some([8, 8, 16, 16])));
        let v = pose_of("R01");
        assert!(
            v["approved_recipe_line"]
                .as_str()
                .unwrap()
                .starts_with("made with seedream5.5"),
            "{v}"
        );
        assert!(
            v["approved_recipe_text"]
                .as_str()
                .unwrap()
                .contains("paste: into 8,8 16 by 16")
        );

        // Opened again to be redone: its picked picture is its own to send.
        let (st, _) = post(&srv, "/api/poses/R01/unlock?look=chalk", json!({}));
        assert_eq!(st, 200);
        let v = pose_of("R01");
        assert_eq!((&v["own_on"], &v["own_can"]), (&json!(false), &json!(true)));
        assert!(!refs(&v).contains(&"own".to_owned()));
        let (st, v) = post(&srv, "/api/poses/R01/refs?look=chalk", json!({"own": true}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["own_on"], true);
        assert!(refs(&v).contains(&"own".to_owned()), "{v}");
        assert!(pose_sent(&run, "R01").contains(&"own".to_owned()));
        let own = pose::picture(&run, "R01", &first);
        assert_eq!(pose_ref(&run, "R01", "own"), fs::read(&own).ok());
        // The call sends the candidate's own file: no copy in refs/.
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: crate::theme_generate::GenerateArgs,
        }
        let args = || {
            <Cli as clap::Parser>::parse_from(["gp", "mosshop", "--style", "chalk", "--enhance"]).a
        };
        let mut a = args();
        call_pictures(&run, "R01", &pose_settings(&run, "R01"), &mut a);
        assert_eq!(a.with, vec![format!("own={}", own.display())]);
        assert_eq!(fs::read_dir(run.join("refs")).unwrap().count(), 2);
        // It is still the anchor of the pose that follows it, and that
        // pose sends no @own.
        assert_eq!(pose::followers(&run, "R01"), vec!["R02".to_owned()]);
        assert_eq!(v["anchor_of"], json!(["R02"]));
        let mut b = args();
        call_pictures(&run, "R02", &pose_settings(&run, "R02"), &mut b);
        assert_eq!(b.with, vec![format!("look={}", own.display())]);

        // Taken off again by its own change, the other fields as kept.
        let (st, v) = post(
            &srv,
            "/api/poses/R01/refs?look=chalk",
            json!({"own": false}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["own_on"], false);
        assert!(!refs(&v).contains(&"own".to_owned()), "{v}");
        let mut a = args();
        call_pictures(&run, "R01", &pose_settings(&run, "R01"), &mut a);
        assert!(a.with.is_empty(), "{:?}", a.with);
    }

    /// A candidate of a made-up pose, its picture the bytes `bytes`, with
    /// all a call keeps of what it sent when `sent`.
    fn kept_candidate(
        run: &Path,
        d: &Path,
        cell: &str,
        bytes: &[u8],
        prompt: &str,
        sent: bool,
    ) -> gp_mcp::pose::Candidate {
        use gp_mcp::pose;
        let f = d.join("made.png");
        fs::write(&f, bytes).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.9),
            prompt,
            refs: vec!["orig".into()],
        };
        let orig = d.join("orig.png");
        fs::write(&orig, "the frame").unwrap();
        let all = pose::Sent {
            settings: [("ratio".to_owned(), "auto_1k".to_owned())]
                .into_iter()
                .collect(),
            references: vec![pose::sent_ref(
                run,
                cell,
                "orig",
                &orig,
                &pose::sha_of("the frame"),
                None,
            )],
            call: format!("enhance:{cell}@aa11"),
            task: "task-1".into(),
            ..pose::Sent::default()
        };
        pose::add_candidate_sent(run, cell, &f, &made, sent.then_some(&all)).unwrap()
    }

    /// GitHub issue 115: the recipe check as a page reads it. A pose whose
    /// recipe is whole is complete, one approved before the recipe was
    /// kept names every field as unknown, one whose approved picture is
    /// gone names it, and the counts and the words are the command's.
    #[test]
    fn the_recipe_check_route_names_complete_incomplete_and_missing_poses() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        let (st, b) = get(&srv, "/api/poses/recipe-check?look=chalk");
        assert_eq!(st, 404, "no run of that theme yet: {b}");
        assert_eq!(get(&srv, "/api/poses/recipe-check").0, 400);
        let placed = || pose::Placed {
            rect: [8, 8, 16, 16],
            fit_to: None,
            figure: false,
            placement: String::new(),
        };
        // R01: all of its recipe kept.
        kept_candidate(&run, d.path(), "R01", b"R01, drawn", "Draw him.", true);
        pose::approve_placed(&run, "R01", None, Some(placed())).unwrap();
        // R02: approved before the recipe was kept.
        kept_candidate(&run, d.path(), "R02", b"R02, drawn", "Draw him.", false);
        pose::approve(&run, "R02", None).unwrap();
        let mut r = pose::read(&run, "R02").unwrap();
        r.approved_recipe = None;
        pose::write(&run, &r).unwrap();
        // R03: its approved picture is gone.
        let c = kept_candidate(&run, d.path(), "R03", b"R03, drawn", "Draw him.", true);
        pose::approve_placed(&run, "R03", None, Some(placed())).unwrap();
        fs::remove_file(pose::picture(&run, "R03", &c.sha256)).unwrap();
        // R04 is open: not in the check.
        kept_candidate(&run, d.path(), "R04", b"R04, drawn", "Draw him.", true);

        let (st, b) = get(&srv, "/api/poses/recipe-check?look=chalk");
        assert_eq!(st, 200, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(
            v["poses"][0],
            json!({"cell": "R01", "state": "complete", "recipe": true, "unknown": [], "missing": []}),
            "{v}"
        );
        assert_eq!(
            v["poses"][1],
            json!({"cell": "R02", "state": "incomplete", "recipe": false,
                "unknown": ["every field: the record has no recipe"], "missing": []}),
        );
        assert_eq!(v["poses"][2]["cell"], "R03");
        assert_eq!(v["poses"][2]["state"], "incomplete");
        assert_eq!(v["poses"][2]["unknown"], json!([]));
        assert_eq!(
            v["poses"][2]["missing"],
            json!([format!("the approved picture ({})", &c.sha256[..12])])
        );
        assert_eq!(v["poses"].as_array().unwrap().len(), 3);
        assert_eq!(
            (
                &v["approved"],
                &v["complete"],
                &v["with_unknown"],
                &v["with_missing"]
            ),
            (&json!(3), &json!(1), &json!(1), &json!(1))
        );
        assert_eq!(v["all_complete"], false);
        assert_eq!((&v["kept"], &v["all_settled"]), (&json!(0), &json!(false)));
        // The command's own words and poses, of the run folder in the
        // home, which the editor works in.
        let o = crate::theme_pose::run(
            &crate::theme_pose::PoseCmd::RecipeCheck {
                game: "mosshop".into(),
                theme: "chalk".into(),
                run: Some(gp_mcp::pose::run_dir(&srv.paths.home, "mosshop", "chalk")),
                src: None,
            },
            &srv.paths,
        )
        .unwrap();
        assert_eq!(v["text"], o.text);
        assert!(o.text.contains("1 of 3 approved poses"), "{}", o.text);
        for (mine, theirs) in v["poses"]
            .as_array()
            .unwrap()
            .iter()
            .zip(o.json["poses"].as_array().unwrap())
        {
            for k in ["cell", "recipe", "unknown", "missing"] {
                assert_eq!(mine[k], theirs[k]);
            }
        }

        // GitHub issue 101: R02 kept as approved by decision is said, with
        // a state and a count of its own; R03, whose picture is gone, is
        // settled by no decision, and its decision is said all the same.
        pose::keep(
            &run,
            &["R02".to_owned(), "R03".to_owned()],
            "owner",
            "2026-12-02",
            "It stays.",
            true,
        )
        .unwrap();
        let (_, b) = get(&srv, "/api/poses/recipe-check?look=chalk");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(
            v["poses"][1],
            json!({"cell": "R02", "state": "kept", "recipe": false,
                "unknown": ["every field: the record has no recipe"], "missing": [],
                "kept": "by owner on 2026-12-02: It stays."}),
        );
        assert_eq!(v["poses"][2]["state"], "incomplete");
        assert_eq!(v["poses"][2]["kept"], "by owner on 2026-12-02: It stays.");
        assert_eq!(
            (&v["complete"], &v["kept"], &v["all_settled"]),
            (&json!(1), &json!(1), &json!(false))
        );
        assert!(
            v["text"]
                .as_str()
                .unwrap()
                .contains("R02: kept as approved by decision, by owner on 2026-12-02: It stays.\n"),
            "{v}"
        );
    }

    /// GitHub issue 115: the prune's list on the page is the command's
    /// without --write, the POST removes exactly the pictures listed, and
    /// a list that no longer sums to the bytes the person was shown is
    /// refused with nothing removed.
    #[test]
    fn the_prune_route_lists_as_the_command_and_removes_only_what_was_shown() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        assert_eq!(get(&srv, "/api/poses/prune?look=chalk").0, 404);
        let mut shas: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (cell, tries) in [
            ("R01", &["one", "one, again", "one, a third time"][..]),
            ("R02", &["two", "two, once more"][..]),
            ("R03", &["three, a long first try", "three"][..]),
        ] {
            for t in tries {
                let c = kept_candidate(&run, d.path(), cell, t.as_bytes(), "Draw him.", false);
                shas.entry(cell).or_default().push(c.sha256);
            }
        }
        pose::approve(&run, "R01", None).unwrap();
        pose::approve(&run, "R02", None).unwrap();
        let cmd = |keep: usize| {
            crate::theme_pose::run(
                &crate::theme_pose::PoseCmd::Prune {
                    game: "mosshop".into(),
                    theme: "chalk".into(),
                    write: false,
                    keep,
                },
                &srv.paths,
            )
            .unwrap()
        };
        let list = |keep: &str| {
            let (st, b) = get(&srv, &format!("/api/poses/prune?look=chalk{keep}"));
            assert_eq!(st, 200, "{b}");
            serde_json::from_str::<Value>(&b).unwrap()
        };
        // The list, with no keep and with one: the command's, and its words.
        for (query, keep) in [("", 0), ("&keep=0", 0), ("&keep=1", 1)] {
            let (v, o) = (list(query), cmd(keep));
            let mut mine = v.clone();
            mine.as_object_mut().unwrap().remove("text");
            assert_eq!(mine, o.json, "{query}");
            assert_eq!(v["text"], o.text);
            assert_eq!(v["written"], false);
        }
        let shown = list("");
        let total = "one".len() + "one, again".len() + "two".len();
        assert_eq!(shown["bytes"], total);
        assert_eq!(shown["goes"].as_array().unwrap().len(), 3);
        assert_eq!(list("&keep=1")["goes"].as_array().unwrap().len(), 1);
        assert_eq!(get(&srv, "/api/poses/prune?look=chalk&keep=some").0, 400);
        let every = || -> Vec<bool> {
            shas.iter()
                .flat_map(|(cell, s)| s.iter().map(|s| pose::picture(&run, cell, s).is_file()))
                .collect()
        };
        assert_eq!(every(), vec![true; 7]);
        // No total said: nothing is removed.
        let (st, v) = post(&srv, "/api/poses/prune?look=chalk", json!({"keep": 0}));
        assert_eq!(st, 400, "{v}");
        // The list changes after the person read it: another pose is
        // approved, so its older candidate would go too.
        pose::approve(&run, "R03", None).unwrap();
        let (st, v) = post(
            &srv,
            "/api/poses/prune?look=chalk",
            json!({"keep": 0, "expect_bytes": total}),
        );
        assert_eq!(st, 409, "{v}");
        let now = total + "three, a long first try".len();
        assert_eq!(v["bytes"], now, "the list as it is now: {v}");
        assert_eq!(v["written"], false);
        assert!(
            v["error"].as_str().unwrap().contains("nothing was removed"),
            "{v}"
        );
        assert_eq!(every(), vec![true; 7]);
        // The same total with another keep is another list: refused too.
        let (st, _) = post(
            &srv,
            "/api/poses/prune?look=chalk",
            json!({"keep": 1, "expect_bytes": now}),
        );
        assert_eq!(st, 409);
        assert_eq!(every(), vec![true; 7]);
        // What was shown, removed: exactly the listed pictures.
        let shown = list("");
        let (st, v) = post(
            &srv,
            "/api/poses/prune?look=chalk",
            json!({"keep": 0, "expect_bytes": now}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["written"], true);
        assert_eq!(v["goes"], shown["goes"]);
        assert_eq!(v["bytes"], now);
        let gone: Vec<(String, String)> = shown["goes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                (
                    g["cell"].as_str().unwrap().to_owned(),
                    g["sha256"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(gone.len(), 4);
        for (cell, s) in &shas {
            for sha in s {
                let listed = gone.iter().any(|(c, g)| c == cell && g == sha);
                assert_eq!(
                    pose::picture(&run, cell, sha).is_file(),
                    !listed,
                    "{cell} {sha}"
                );
            }
            // Every line stays, the pruned ones marked.
            let c = pose::candidates(&run, cell);
            assert_eq!(c.len(), s.len());
            assert!(
                c.iter()
                    .all(|c| c.pruned == (c.sha256 != *s.last().unwrap()))
            );
        }
        // Nothing more to take.
        let (st, v) = post(
            &srv,
            "/api/poses/prune?look=chalk",
            json!({"expect_bytes": 0}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!((&v["goes"], &v["bytes"]), (&json!([]), &json!(0)));
    }

    /// A stand-in for the image service on this machine, as
    /// theme_generate's tests have one: each text_to_image is a task that
    /// has succeeded at once, its output a small picture of a figure, of
    /// another colour each task. A request whose words hold `refuse-this`
    /// is answered HTTP 400 with the service's too-long reply. Every
    /// request is said on the channel.
    pub(crate) fn stand_in_service() -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read as _, Write as _};
        const REFUSAL: &str = r#"{"error":"Validation of body failed","issues":[{"code":"too_big","maximum":4000,"path":["promptText"],"message":"Too big: expected string to have <=4000 characters"}]}"#;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let me = base.clone();
        std::thread::spawn(move || {
            let mut tasks = 0u32;
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break None;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&req[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while req.len() < head_end + len {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                }
                let mut words = head.split_whitespace();
                let (method, path) = (
                    words.next().unwrap_or("").to_owned(),
                    words.next().unwrap_or("").to_owned(),
                );
                let _ = tx.send(format!("{method} {path}"));
                let said = String::from_utf8_lossy(&req[head_end..]).to_string();
                let (status, kind, body): (&str, &str, Vec<u8>) =
                    if method == "POST" && said.contains("refuse-this") {
                        ("400 Bad Request", "application/json", REFUSAL.into())
                    } else if method == "POST" {
                        tasks += 1;
                        (
                            "200 OK",
                            "application/json",
                            json!({"id": format!("t{tasks}")}).to_string().into(),
                        )
                    } else if path == "/v1/organization" {
                        (
                            "200 OK",
                            "application/json",
                            json!({"creditBalance": 100_000}).to_string().into(),
                        )
                    } else if let Some(t) = path.strip_prefix("/v1/tasks/") {
                        let out = format!("{me}/out/{t}.png");
                        (
                            "200 OK",
                            "application/json",
                            json!({"status": "SUCCEEDED", "output": [out]})
                                .to_string()
                                .into(),
                        )
                    } else {
                        let n: u8 = path
                            .trim_start_matches("/out/t")
                            .trim_end_matches(".png")
                            .parse()
                            .unwrap_or(0);
                        ("200 OK", "image/png", figure([20 * n, 60, 200, 255]).png())
                    };
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        (base, rx)
    }

    /// A made-up figure: a box of one colour on the key colour.
    pub(crate) fn figure(colour: [u8; 4]) -> gp_theme::pix::Rgba {
        let mut p = gp_theme::pix::Rgba::new(32, 32);
        p.pixels.fill([255, 0, 255, 255]);
        for y in 4..28 {
            for x in 4..28 {
                p.set(x, y, colour);
            }
        }
        p
    }

    /// GitHub issue 115: a remake makes each named pose again beside what
    /// it has. An approved pose gets one more candidate and its record,
    /// its approval and picked candidate among it, is byte for byte as it
    /// was, with the approved picture back in its cell of the run's sheet;
    /// an open pose gets one too with its words unwritten; a call the
    /// service rejects is reported failed with the service's reason; and a
    /// pose that is being made refuses the whole remake with nothing paid.
    /// The image service is a stand-in on this machine, and each call is
    /// made by gp theme generate's own paid run with a made-up call, since
    /// the real plan cuts its piece from a ROM.
    #[test]
    fn a_remake_adds_a_candidate_beside_each_pose_and_leaves_its_record_as_it_was() {
        use crate::theme_generate as tg;
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose::run_dir(&srv.paths.home, "mosshop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::create_dir_all(run.join("pieces")).unwrap();
        fs::create_dir_all(run.join("poses")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "R01", "slot": "entity.baker", "label": "baker", "pose": "stands"},
                {"cell": "R02", "slot": "entity.baker", "label": "baker", "pose": "kneads"},
                {"cell": "R03", "slot": "entity.baker", "label": "baker", "pose": "waves"},
            ]}]})
            .to_string(),
        )
        .unwrap();
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: tg::GenerateArgs,
        }
        let a = <Cli as clap::Parser>::parse_from([
            "gp",
            "mosshop",
            "--style",
            "chalk",
            "--enhance",
            "--silhouette",
        ])
        .a;
        let own_model = a.enhance_model.clone();
        fs::write(
            tg::enhance_args_path(&run),
            serde_json::to_string(&a).unwrap(),
        )
        .unwrap();
        for cell in ["R01", "R02", "R03"] {
            fs::write(
                run.join("pieces").join(format!("{cell}.png")),
                figure([90, 50, 30, 255]).png(),
            )
            .unwrap();
        }
        // R01 and R03 are approved, R03's words more than the service
        // takes; R02 is open, with words of its own and no candidate.
        let was1 = kept_candidate(
            &run,
            d.path(),
            "R01",
            &figure([10, 200, 10, 255]).png(),
            "Draw the baker standing.",
            true,
        );
        let was3 = kept_candidate(
            &run,
            d.path(),
            "R03",
            &figure([10, 10, 200, 255]).png(),
            "Draw the baker waving. refuse-this",
            true,
        );
        // R01's cell of the run's sheet, holding its approved picture.
        let sheet = d.path().join("sheet-01.out.png");
        fs::write(&sheet, gp_theme::pix::Rgba::new(256, 256).png()).unwrap();
        fs::create_dir_all(run.join("poses").join("R01")).unwrap();
        fs::write(
            pose::frame_path(&run, "R01"),
            json!({"size": [16, 16], "paste": {
                "sheet": sheet, "rect": [8, 8, 16, 16], "grid": [64, 64],
            }})
            .to_string(),
        )
        .unwrap();
        tg::paste(
            &pose::picture(&run, "R01", &was1.sha256),
            &tg::paste_of(&run, "R01").unwrap(),
        )
        .unwrap();
        pose::approve(&run, "R01", None).unwrap();
        pose::approve(&run, "R03", None).unwrap();
        pose::set_prompt(&run, "R02", "Draw the baker kneading.").unwrap();
        let sheet_was = fs::read(&sheet).unwrap();
        let records = || -> Vec<Vec<u8>> {
            ["R01", "R02", "R03"]
                .iter()
                .map(|c| fs::read(pose::record_path(&run, c)).unwrap())
                .collect()
        };
        let records_were = records();
        let lines = |cell: &str| {
            fs::read_to_string(run.join("poses").join(format!("{cell}.candidates.jsonl")))
                .unwrap_or_default()
        };
        let (line1, line3) = (lines("R01"), lines("R03"));

        // What makes a call here: the paid run, on the stand-in service.
        let (api, said) = stand_in_service();
        let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();
        let sheet_after_call = Arc::new(Mutex::new(None::<Vec<u8>>));
        // The calls being made now, and the most there were at a moment.
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct InFlight<'a>(&'a AtomicUsize);
        impl Drop for InFlight<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let in_flight = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let maker: Maker = {
            let (run, game, sheet, seen, flight) = (
                run.clone(),
                d.path().to_owned(),
                sheet.clone(),
                sheet_after_call.clone(),
                in_flight.clone(),
            );
            Arc::new(move |a, _| {
                let cell = a.only.first().cloned().unwrap_or_default();
                let now = flight.0.fetch_add(1, Ordering::SeqCst) + 1;
                flight.1.fetch_max(now, Ordering::SeqCst);
                let held = InFlight(&flight.0);
                // The call is the editor's GENERATE's, for this pose alone.
                if a.only.len() != 1 || !a.person || !a.leave_args || !a.again || !a.no_fit {
                    bail!("{cell}: not the call the editor's GENERATE makes");
                }
                // gp theme generate's own gate on an approved pose.
                if pose::approved(&run, &cell) != a.beside_approved {
                    bail!("{cell}: approved in the pose editor, so locked: no call for it");
                }
                let id = format!("enhance:{cell}");
                let call = tg::Call {
                    id: id.clone(),
                    kind: "cell".into(),
                    model: a.enhance_model.clone(),
                    ratio: "auto_1k".into(),
                    quality: None,
                    background: None,
                    prompt: pose::next_prompt(&run, &cell).unwrap_or_default(),
                    seed: None,
                    refs: vec![(
                        "orig".into(),
                        tg::Source::File(run.join("pieces").join(format!("{cell}.png"))),
                    )],
                    out: run.join(format!("{cell}.enhanced.png")),
                    paste: tg::paste_of(&run, &cell),
                    credits: 2,
                    slots: Vec::new(),
                    cells: vec![cell.clone()],
                };
                let mut a = a.clone();
                a.api.clone_from(&api);
                a.poll_ms = 1;
                a.concurrency = 1;
                let key = crate::theme_runway::Key::new("test-key-12345", "the test").unwrap();
                let client = crate::theme_runway::Client::new(&api, key);
                let ledger = tg::Ledger::open(&run.join("ledger.jsonl"))?;
                let o = tg::paid_run(
                    &a,
                    &game,
                    &run,
                    &run.join("sheets"),
                    &tg::Manifest::default(),
                    vec![call],
                    ledger,
                    100_000,
                    "",
                    2,
                    &[id].into_iter().collect(),
                    &client,
                );
                if cell == "R01" {
                    *seen.lock().unwrap() = fs::read(&sheet).ok();
                }
                // The six poses of the last remake hold their turn a
                // while, so those made side by side are counted.
                if cell.starts_with('S') {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                drop(held);
                o
            })
        };
        REMAKE_MAKERS.lock().unwrap().push((run.clone(), maker));
        let wait = |id: &str| -> Value {
            for _ in 0..3000 {
                let (st, b) = get(&srv, &format!("/api/poses/remake/{id}?look=chalk"));
                assert_eq!(st, 200, "{b}");
                let v: Value = serde_json::from_str(&b).unwrap();
                if v["state"] == "done" {
                    return v;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("the remake did not end");
        };

        // What is refused before anything is paid.
        for (body, status) in [
            (json!({}), 400),
            (json!({"cells": []}), 400),
            (json!({"cells": ["R01"], "character": "baker"}), 400),
            (
                json!({"cells": ["R01"], "models": ["a_model_of_ours"]}),
                400,
            ),
            (json!({"cells": ["R01"], "each": 9}), 400),
            (json!({"cells": ["R09"]}), 404),
            (json!({"character": "nobody"}), 404),
        ] {
            let (st, v) = post(&srv, "/api/poses/remake?look=chalk", body.clone());
            assert_eq!(st, status, "{body}: {v}");
        }
        assert_eq!(get(&srv, "/api/poses/remake/nothing?look=chalk").0, 404);
        // A pose that is being made refuses the whole remake.
        making_set(&run, "R02", true);
        let (st, v) = post(
            &srv,
            "/api/poses/remake?look=chalk",
            json!({"cells": ["R01", "R02"]}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("R02 is being made already"),
            "{v}"
        );
        making_set(&run, "R02", false);
        assert!(!making_now(&run, "R01"), "nothing was started");
        assert_eq!(posts(), 0);
        assert!(!run.join("remakes").exists());

        // The remake: it answers at once, with its id and its paid calls.
        let (st, v) = post(
            &srv,
            "/api/poses/remake?look=chalk",
            json!({"cells": ["R01", "R02", "R03"]}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["calls"], 3);
        assert_eq!(v["state"], "making");
        assert_eq!(v["poses"][0]["approved"]["sha256"], was1.sha256);
        assert_eq!(v["poses"][1]["approved"], Value::Null);
        assert_eq!(v["poses"][2]["calls"][0]["model"], own_model);
        let id = v["id"].as_str().unwrap().to_owned();
        let v = wait(&id);
        assert_eq!(posts(), 3, "one paid call a pose");
        let pose_of = |v: &Value, cell: &str| -> Value {
            v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["cell"] == cell)
                .unwrap()
                .clone()
        };
        // R01, approved: one more candidate beside the approved one.
        let p = pose_of(&v, "R01");
        assert_eq!(p["state"], "made", "{p}");
        assert_eq!(
            p["approved"],
            json!({"sha256": was1.sha256, "outline": 0.9, "round": 1, "model": "seedream5.5"})
        );
        let c1 = pose::candidates(&run, "R01");
        assert_eq!(c1.len(), 2);
        assert_eq!(p["new"]["sha256"], c1[1].sha256);
        assert_ne!(c1[1].sha256, was1.sha256);
        assert_eq!(p["new"]["outline"], json!(c1[1].outline));
        assert!(c1[1].outline.is_some(), "scored against its piece");
        assert_eq!(p["new"]["round"], 2);
        assert_eq!(p["calls"][0]["new"], p["new"]);
        assert_eq!(c1[1].prompt, "Draw the baker standing.");
        assert!(
            lines("R01").starts_with(&line1),
            "the earlier line as it was"
        );
        let r = pose::read(&run, "R01").unwrap();
        assert!(r.approved && r.picked == was1.sha256);
        assert!(pose::picture(&run, "R01", &was1.sha256).is_file());
        // The call pasted its picture into the cell, and the approved one
        // is back there.
        let after_call = sheet_after_call.lock().unwrap().clone().unwrap();
        assert_ne!(after_call, sheet_was);
        assert_eq!(fs::read(&sheet).unwrap(), sheet_was);
        assert_eq!(p["note"], Value::Null);
        // R02, open: its first candidate, made with its saved words.
        let p = pose_of(&v, "R02");
        assert_eq!(p["state"], "made", "{p}");
        assert_eq!(p["approved"], Value::Null);
        let c2 = pose::candidates(&run, "R02");
        assert_eq!(c2.len(), 1);
        assert_eq!(p["new"]["sha256"], c2[0].sha256);
        assert_eq!(c2[0].prompt, "Draw the baker kneading.");
        assert!(!pose::approved(&run, "R02"));
        // R03: the service's reason, and no candidate.
        let p = pose_of(&v, "R03");
        assert_eq!(p["state"], "failed", "{p}");
        let reason = "HTTP 400: promptText: Too big: expected string to have <=4000 characters";
        assert_eq!(
            p["why"],
            format!("{own_model}: enhance:R03: {reason}"),
            "{p}"
        );
        assert_eq!(p["calls"][0]["state"], "failed");
        assert_eq!(p["new"], Value::Null);
        assert_eq!(p["approved"]["sha256"], was3.sha256);
        assert_eq!(lines("R03"), line3);
        assert!(pose::approved(&run, "R03"));
        // No record was written: approved, picked and the words, byte for
        // byte.
        assert_eq!(records(), records_were);
        // Each pose's state is the editor's too, and none is being made.
        for (cell, state) in [("R01", "done"), ("R02", "done"), ("R03", "failed")] {
            assert!(!making_now(&run, cell));
            let m: Value =
                serde_json::from_str(&fs::read_to_string(making_path(&run, cell)).unwrap())
                    .unwrap();
            assert_eq!(m["state"], state, "{cell}");
        }
        // The remake is kept in the run, for a server started again.
        let kept: Value =
            serde_json::from_str(&fs::read_to_string(remake_path(&run, &id)).unwrap()).unwrap();
        assert_eq!(kept, v);

        // Several models and rounds: a call each, one after another.
        let (st, v) = post(
            &srv,
            "/api/poses/remake?look=chalk",
            json!({"cells": ["R02"], "models": ["seedream5.5", "gen4_image_turbo"], "each": 2}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["calls"], 4);
        let v = wait(v["id"].as_str().unwrap());
        assert_eq!(posts(), 4);
        let c2 = pose::candidates(&run, "R02");
        assert_eq!(c2.len(), 5);
        let models: Vec<&str> = c2[1..].iter().map(|c| c.model.as_str()).collect();
        assert_eq!(
            models,
            [
                "seedream5.5",
                "gen4_image_turbo",
                "seedream5.5",
                "gen4_image_turbo"
            ]
        );
        let p = pose_of(&v, "R02");
        assert_eq!(p["new"]["sha256"], c2[4].sha256, "the newest");
        assert!(
            p["calls"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["state"] == "made")
        );
        assert_eq!(records(), records_were);

        // A character's poses are those whose record names it.
        let mut r = pose::read(&run, "R02").unwrap();
        r.character = "baker".into();
        pose::write(&run, &r).unwrap();
        assert_eq!(character_cells(&run, "baker"), vec!["R02".to_owned()]);
        making_set(&run, "R02", true);
        let (st, v) = post(
            &srv,
            "/api/poses/remake?look=chalk",
            json!({"character": "baker"}),
        );
        making_set(&run, "R02", false);
        assert_eq!(st, 409, "{v}");
        assert!(v["error"].as_str().unwrap().contains("R02"), "{v}");
        assert_eq!(posts(), 0);

        // Six poses in one remake: at most REMAKE_AT_ONCE are being made
        // at any moment, the rest wait in the order given, and all end
        // made.
        let six = ["S01", "S02", "S03", "S04", "S05", "S06"];
        for cell in six {
            fs::write(
                run.join("pieces").join(format!("{cell}.png")),
                figure([90, 50, 30, 255]).png(),
            )
            .unwrap();
            pose::set_prompt(&run, cell, "Draw the baker's stool.").unwrap();
        }
        in_flight.1.store(0, Ordering::SeqCst);
        let (st, v) = post(&srv, "/api/poses/remake?look=chalk", json!({"cells": six}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["calls"], 6);
        let id = v["id"].as_str().unwrap().to_owned();
        let mut most = 0;
        let mut waited = false;
        let v = loop {
            let (_, b) = get(&srv, &format!("/api/poses/remake/{id}?look=chalk"));
            let v: Value = serde_json::from_str(&b).unwrap();
            let states: Vec<&str> = v["poses"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["state"].as_str().unwrap())
                .collect();
            let making = states.iter().filter(|s| **s == "making").count();
            assert!(making <= REMAKE_AT_ONCE, "{states:?}");
            most = most.max(making);
            // The order given: no pose is begun before one named earlier.
            if let Some(w) = states.iter().position(|s| *s == "waiting") {
                waited = true;
                assert!(states[w..].iter().all(|s| *s == "waiting"), "{states:?}");
            }
            if v["state"] == "done" {
                break v;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert!(waited, "some poses waited their turn");
        assert_eq!(most, REMAKE_AT_ONCE, "and four were made side by side");
        assert_eq!(in_flight.1.load(Ordering::SeqCst), REMAKE_AT_ONCE);
        assert_eq!(in_flight.0.load(Ordering::SeqCst), 0);
        for (p, cell) in v["poses"].as_array().unwrap().iter().zip(six) {
            assert_eq!(
                (&p["cell"], &p["state"]),
                (&json!(cell), &json!("made")),
                "{p}"
            );
            assert_eq!(pose::candidates(&run, cell).len(), 1);
            assert!(!making_now(&run, cell));
        }
        assert_eq!(posts(), 6);
        REMAKE_MAKERS.lock().unwrap().retain(|(r, _)| r != &run);
    }

    /// GitHub issue 129: a home's run folder made from the pose run the
    /// theme's source keeps opens in the pose editor: the list and the
    /// pose read, with no picture of the original's shape in the folder,
    /// the picked picture is served. The home is linked to the source
    /// (GitHub issue 141), so UNLOCK writes the source's record and says
    /// nothing of the home.
    #[test]
    fn a_home_made_from_the_source_opens_in_the_pose_editor() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let srv = server(d.path());
        let run = pose_run(&srv, d.path(), false);
        let first = pose::candidates(&run, "R01")[0].sha256.clone();
        pose::approve(&run, "R01", Some(&first)).unwrap();
        // The source's copy as an approval lands it: the records, the
        // sheets, and the picked picture under kept/. No original.
        let source = d.path().join("src/pose-run");
        fs::create_dir_all(source.join("kept")).unwrap();
        fs::create_dir_all(source.join("poses/R01")).unwrap();
        fs::create_dir_all(source.join("sheets")).unwrap();
        for f in [
            "poses/R01.toml",
            "poses/R01.candidates.jsonl",
            "sheets/sheets.json",
        ] {
            fs::copy(run.join(f), source.join(f)).unwrap();
        }
        fs::copy(
            pose::picture(&run, "R01", &first),
            source.join("kept").join(format!("{first}.png")),
        )
        .unwrap();
        fs::remove_dir_all(&run).unwrap();
        let made = pose::seed_home(&run, &source).unwrap();
        assert!(made.made());
        assert_eq!(made.picked, ["R01"]);
        assert!(!pose::original_path(&run, "R01").exists());

        let (st, b) = get(&srv, "/api/poses?look=chalk");
        assert_eq!(st, 200, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        let r01 = v["poses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["cell"] == "R01")
            .unwrap();
        assert_eq!(r01["approved"], true);
        let (st, b) = get(&srv, "/api/poses/R01?look=chalk");
        assert_eq!(st, 200, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["approved"], true);
        assert_eq!(v["picked"], json!(first));
        let (st, _) = get(&srv, &format!("/api/poses/R01/{first}.png?look=chalk"));
        assert_eq!(st, 200);
        // The original is not kept in a source, and the route says so.
        let (st, _) = get(&srv, "/api/poses/R01/original.png?look=chalk");
        assert_eq!(st, 404);
        // A second call copies nothing.
        assert!(!pose::seed_home(&run, &source).unwrap().made());

        // While the pose is being made the reply has no `built`, which
        // the page asks for once a second; the reply after it has.
        assert!(v.get("built").is_some());
        fs::write(making_path(&run, "R01"), r#"{"state": "making"}"#).unwrap();
        MAKING.lock().unwrap().push((run.clone(), "R01".to_owned()));
        let (_, b) = get(&srv, "/api/poses/R01?look=chalk");
        MAKING.lock().unwrap().retain(|(r, _)| r != &run);
        let during: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(during["making"]["state"], "making");
        assert_eq!(during.get("built"), None);
        fs::remove_file(making_path(&run, "R01")).unwrap();
        let (_, b) = get(&srv, "/api/poses/R01?look=chalk");
        let after: Value = serde_json::from_str(&b).unwrap();
        assert!(after.get("built").is_some());

        // UNLOCK changes the source's record: one copy.
        let (st, v) = post(&srv, "/api/poses/R01/unlock?look=chalk", json!({}));
        assert_eq!(st, 200);
        assert_eq!(v["approved"], false);
        assert_eq!(v.get("home_only"), None);
        assert!(!pose::read(&source, "R01").unwrap().approved);
        assert!(!run.join("poses/R01.toml").exists());
        // Unlocked already: nothing changes and nothing is said.
        let (_, v) = post(&srv, "/api/poses/R01/unlock?look=chalk", json!({}));
        assert_eq!(v.get("home_only"), None);
        // A theme's name goes into a path and is checked as a game's is.
        let (st, _) = get(&srv, "/api/poses?look=..%2Fchalk");
        assert_ne!(st, 200);
    }

    /// The pose workspace takes an actor (GitHub issue 169): GET api/poses
    /// names each pose's actor and lists the actors with the ladder's
    /// state, and a pose whose picture draws another actor's sprite is
    /// refused for the actor it is made for.
    #[test]
    fn a_pose_is_its_actors_and_cant_be_made_for_another() {
        use gp_theme::record_format::Kind;
        use gp_theme_records::actor::{self, Actor};
        use gp_theme_records::picture::{Draws, Picture};
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("pond-src");
        let run = src.join("pose-run");
        let poses = run.join("poses");
        std::fs::create_dir_all(&poses).unwrap();
        for (cell, sprite) in [("R01", "sprite-frog-1f@0"), ("R02", "sprite-frog-1f@1")] {
            let r = gp_theme_records::pose::Record {
                cell: cell.into(),
                ..Default::default()
            };
            let c = super::json!({"cell": cell, "pictures": [sprite]});
            let p = Picture::from_pose(&r, Draws::from_cell("sheet-01", &c)).unwrap();
            std::fs::write(
                poses.join(format!("{cell}.toml")),
                gp_theme_records::picture::text(Kind::Pose, &p).unwrap(),
            )
            .unwrap();
        }
        for (name, cell) in [("frog", "R01"), ("toad", "R02")] {
            let a = Actor {
                name: name.into(),
                pictures: vec![cell.into()],
                ..Actor::default()
            };
            actor::write(&src, &a).unwrap();
        }
        // R01 is the frog's; made for the toad it is refused.
        assert_eq!(super::pose_actor_refusal(&run, "R01", None), None);
        let e = super::pose_actor_refusal(&run, "R01", Some("toad")).unwrap();
        assert!(e.contains("actor frog's, not actor toad's"), "{e}");
        assert!(super::pose_actor_refusal(&run, "R01", Some("newt")).is_some());
        let mut v = super::json!({"poses": [
            {"cell": "R01", "approved": true, "candidates": 2},
            {"cell": "R02", "approved": false, "candidates": 0},
            {"cell": "R03", "approved": false, "candidates": 1},
        ]});
        let actors = super::pose_actors(&run, &mut v);
        assert_eq!(v["poses"][0]["actor"], "frog");
        assert_eq!(v["poses"][1]["actor"], "toad");
        assert!(v["poses"][2].get("actor").is_none());
        assert_eq!(actors[0]["name"], "frog");
        assert_eq!(actors[0]["state"], "done");
        assert_eq!(actors[1]["state"], "no look pose");
    }
}
