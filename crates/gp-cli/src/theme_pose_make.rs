//! `gp theme pose make`: every pose of one new character of a theme, each
//! one paid call (docs/theme-kit.md, "A new character's poses").
//!
//! The rule. Every pose sends the original and its outline (`@orig`,
//! `@outline`) and nothing else: the original and its silhouette do the
//! work, and the character's words (his layer) keep his poses one
//! character. A reference picture goes only where a pose needs one, when
//! the owner asks: `--look CELL` then sends that pose's picture as
//! `@look` with every pose of the spec. It is never the default and
//! nothing here suggests it (the owner, 2026-12-03 and 2026-12-04:
//! "references are only when required, otherwise we let the model do the
//! work"). Nothing is approved here.
//!
//! The colour bank. A character whose sprite codes the board shows in
//! several colour banks shares them with other things, and a plain fit
//! of his pose would replace every bank's picture (GitHub issue 137).
//! `--bank K` says the bank the game draws him in and is kept on his
//! layer. The fit step the command prints carries the bank
//! [`editor::pose_bank_for`] decides, the same function APPROVE asks,
//! and a pose with no bank to go under stops the run before it pays.
//!
//! What it does, in order:
//!
//! 1. It plans in memory. For each cell of the spec it makes the record
//!    the pose editor's `CELL/own` would write ([`layers::with_own`]),
//!    the references `CELL/refs` would leave
//!    ([`editor::pose_sent_set`]) and the prompt the call would send
//!    ([`layers::compose`]). A dry run stops here and has written nothing.
//! 2. It refuses the whole run when any cell is approved, is being made,
//!    names a reference it does not send, has a prompt over the model's
//!    limit, or would send other references than the rule's.
//! 3. It writes, through the functions the editor's routes call: the
//!    character's layers ([`layers::save`]), each pose's own parts
//!    ([`layers::set_own`]) and its references
//!    ([`editor::pose_refs_change`]).
//! 4. It reads each pose back from the running gp serve and holds the
//!    reply against the plan.
//! 5. It asks that gp serve to GENERATE each pose, four at a time.
//!
//! Why gp serve makes the calls. The editor's GENERATE keeps the poses
//! being made in a table in gp serve's own process, and gp theme generate
//! locks the run folder by process id. A call made in this process would
//! show in the editor as a GENERATE that died, and the two processes
//! would refuse each other's calls on the lock. So step 5 goes over gp
//! serve's HTTP API, the same route the editor's button posts to, and
//! the command fails before it writes when no gp serve runs for the home.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::mechanic::server as editor;
use crate::theme_runway as rw;

/// How many poses are being made at a time, as the page's remake has it.
pub(crate) const AT_ONCE: usize = 4;

/// One cell of the spec: the pose's own parts of its prompt.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CellSpec {
    /// The pose sentence.
    pub pose: String,
    /// The pose's own additions, sent last.
    #[serde(default)]
    pub extra: String,
    /// The thing in the pose the game draws itself, by its name.
    #[serde(default)]
    pub game_draws: String,
    /// Shared parts the pose leaves out.
    #[serde(default)]
    pub off: Vec<String>,
    /// The pose's scene, where the theme keeps several.
    #[serde(default)]
    pub scene: Option<String>,
}

/// The spec file's cells, in the order of their names. The file is JSON,
/// one object: `{"CELL": {"pose": "...", "extra": "...", "game_draws":
/// "...", "off": ["..."], "scene": "..."}}`. Only `pose` is required. A
/// field left out is empty, so the spec is the whole of the pose's own
/// parts.
pub(crate) fn spec_of(text: &str) -> Result<BTreeMap<String, CellSpec>> {
    let spec: BTreeMap<String, CellSpec> = serde_json::from_str(text).map_err(|e| {
        anyhow!(
            "the spec is JSON, one object of cells, {{\"CELL\": {{\"pose\": \"...\", \"extra\": \"...\", \"game_draws\": \"...\", \"off\": [\"...\"]}}}}: {e}"
        )
    })?;
    if spec.is_empty() {
        bail!("the spec names no cell");
    }
    for cell in spec.keys() {
        if cell.is_empty() || pose::safe(cell) != *cell {
            bail!("{cell:?} is no cell's name");
        }
    }
    Ok(spec)
}

/// A call of the command.
#[derive(Clone, Copy)]
pub(crate) struct Make<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub character: &'a str,
    pub describe: Option<&'a str>,
    pub spec: &'a BTreeMap<String, CellSpec>,
    /// What the look sentence names of the character.
    pub look_features: Option<&'a str>,
    pub look: Option<&'a str>,
    pub scene: Option<&'a str>,
    /// The colour bank the game draws the character in, kept on his
    /// layer.
    pub bank: Option<u8>,
    /// The ground his poses are sent and drawn on, kept on his layer
    /// (`layers::GROUNDS`).
    pub ground: Option<&'a str>,
    /// Make approved poses of the spec again: each is opened as the
    /// editor's UNLOCK opens it (its history and the theme's picture stay
    /// until another is approved). The owner's word only.
    pub redo: bool,
    /// The theme folder APPROVE fits the poses into, when the screen
    /// offers the theme; else the theme the run names.
    pub copy: Option<&'a Path>,
    /// The colour banks the board shows each sprite picture in.
    pub board: Option<&'a BTreeMap<String, BTreeSet<u8>>>,
}

/// One pose as planned: what its call would send.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Planned {
    pub cell: String,
    /// How many parts the game draws the pose in; 1 for one picture.
    pub parts: usize,
    /// The references the call sends, by tag.
    pub refs: Vec<String>,
    /// The pose whose picture goes as `@look`.
    pub look: Option<String>,
    pub prompt_chars: usize,
    /// The longest prompt the model takes.
    pub limit: usize,
    /// gp's estimate of the call's cost.
    pub credits: u32,
    /// The colour bank its fit goes under, none for a plain fit.
    pub bank: Option<u8>,
    /// Why the pose can't be made as it stands.
    pub problems: Vec<String>,
    /// What to look at before paying, that stops nothing: words that name
    /// something out of the picture, and what the original's white pen
    /// allows of eyes and teeth (GitHub issue 224).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip)]
    pub prompt: String,
    #[serde(skip)]
    own: layers::Own,
}

/// The plan of a call.
pub(crate) struct Plan {
    /// The model the run's own calls go to.
    pub model: String,
    pub cells: Vec<Planned>,
    /// What is wrong with the call as a whole.
    pub problems: Vec<String>,
    /// Whether the character's layer would be written.
    pub saves_layer: bool,
    /// Whether the character's look features would be written.
    pub saves_features: bool,
    /// The colour bank that would be kept for the character.
    pub saves_bank: Option<u8>,
    /// The ground that would be kept for the character.
    pub saves_ground: Option<String>,
    /// The theme folder the poses are fitted into.
    pub copy: Option<PathBuf>,
}

impl Plan {
    fn all_problems(&self) -> Vec<String> {
        let mut out = self.problems.clone();
        for c in &self.cells {
            out.extend(c.problems.iter().map(|p| format!("{}: {p}", c.cell)));
        }
        out
    }

    fn credits(&self) -> u32 {
        self.cells.iter().map(|c| c.credits).sum()
    }
}

/// The references the rule gives a pose: the original and its outline,
/// and the look when one is named.
fn wanted(look: Option<&str>) -> Vec<String> {
    let mut w = vec!["orig".to_owned(), "outline".to_owned()];
    if look.is_some() {
        w.push("look".to_owned());
    }
    w
}

/// Whether the run's sheets list `cell`.
fn in_sheets(run: &Path, cell: &str) -> bool {
    std::fs::read_to_string(gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .any(|c| c["cell"].as_str() == Some(cell))
        })
}

/// gp's estimate of one call of the run's model, as gp theme generate
/// counts an enhance call.
fn call_credits(a: &crate::theme_generate::GenerateArgs) -> u32 {
    let model = a.enhance_model.as_str();
    if model == "gpt_image_2" {
        return match a.quality.as_str() {
            "low" => 1,
            "medium" => 5,
            _ => 20,
        };
    }
    let ratio = crate::theme_generate::enhance_ratio(model, 1, 1);
    rw::credits(model, ratio, None, 1).unwrap_or(2)
}

/// The plan: each pose as its call would be after the command's writes,
/// made in memory. `making` says whether a pose is being made now. It
/// writes nothing.
pub(crate) fn plan(run: &Path, m: &Make, making: &dyn Fn(&str) -> bool) -> Plan {
    let mut problems = Vec::new();
    let args = editor::enhance_args(run);
    if let Err(e) = &args {
        problems.push(e.clone());
    }
    let model = args
        .as_ref()
        .map(|a| a.enhance_model.clone())
        .unwrap_or_default();
    let credits = args.as_ref().map_or(0, call_credits);
    let limit = rw::prompt_limit(&model);
    let key = format!("character:{}", m.character);
    let had = layers::read(run);
    if had.is_none() {
        problems.push("this theme has no prompt layers yet: migrate its prompts first (gp theme prompts migrate)".to_owned());
    }
    let had = had.unwrap_or_default();
    // A character may keep no description and a pose no sentence of its
    // own: the references carry who he is and how he stands, and words
    // are a correction where a picture came back wrong (the owner,
    // 2026-12-06; GitHub issue 220's last round: 18 of 18 held the
    // character and the body with neither, and what was lost was whether
    // the eyes are open). `--describe ""` takes a kept description off.
    let kept = had
        .characters
        .get(m.character)
        .map(|c| c.description.trim().to_owned());
    let mut saves_layer = false;
    let l = match (m.describe.map(str::trim), &kept) {
        (Some(d), k) if k.as_deref() != Some(d) => {
            let mut l = had.clone();
            l.characters
                .entry(m.character.to_owned())
                .or_insert_with(|| layers::Words {
                    name: m.character.to_owned(),
                    ..layers::Words::default()
                })
                .description = d.to_owned();
            saves_layer = true;
            l
        }
        (None, None) => {
            problems.push(format!(
                "the theme keeps no character {}: name him with --describe \"He is ...\", or --describe \"\" for none",
                m.character
            ));
            had.clone()
        }
        _ => had.clone(),
    };
    // What the look sentence names of him, saved when new or changed.
    let features = format!("{key}:look_features");
    let mut saves_features = false;
    let l = match m.look_features.map(str::trim) {
        Some("") => {
            problems.push("--look-features is empty: name what to take from the look, such as \"hat, face, colours\"".to_owned());
            l
        }
        Some(f)
            if had
                .characters
                .get(m.character)
                .is_none_or(|c| c.look_features.trim() != f) =>
        {
            match layers::with_text(&l, &features, f) {
                Ok(with) => {
                    saves_features = true;
                    with
                }
                Err(e) => {
                    problems.push(e);
                    l
                }
            }
        }
        _ => l,
    };
    // His ground: this call's, else the one kept for him, else magenta.
    // The prompts below are composed with it, as a call would send them.
    let magenta = layers::GROUNDS[0].0;
    let kept_ground = had
        .characters
        .get(m.character)
        .map(|c| c.ground.trim().to_owned())
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| magenta.to_owned());
    let mut saves_ground = None;
    let mut l = l;
    if let Some(g) = m.ground.map(str::trim) {
        if layers::ground_rgb(g).is_none() {
            problems.push(format!(
                "--ground {g}: a ground is {}",
                layers::GROUNDS.map(|x| x.0).join(", ")
            ));
        } else if g != kept_ground {
            saves_ground = Some(g.to_owned());
            if let Some(c) = l.characters.get_mut(m.character) {
                c.ground = g.to_owned();
            }
        }
    }
    let ground = saves_ground.clone().unwrap_or(kept_ground);
    // The colour bank: this call's, else the one kept for him.
    let kept_bank = had.characters.get(m.character).and_then(|c| c.bank);
    if let Some(k) = m.bank.filter(|k| *k > 3) {
        problems.push(format!(
            "--bank {k}: a colour bank is 0 to 3, the low two bits of the sprite's flags"
        ));
    }
    let bank = m.bank.filter(|k| *k <= 3);
    let saves_bank = bank.filter(|k| Some(*k) != kept_bank);
    let said = bank.or(kept_bank);
    let copy: Option<PathBuf> = m
        .copy
        .map(Path::to_path_buf)
        .or_else(|| args.as_ref().ok().and_then(|a| a.theme.clone()));
    // The look: another pose with a picture to send. Its picked picture
    // goes, else its newest candidate, as the editor's route sends it.
    let mut look = m.look;
    if let Some(lk) = m.look {
        let why = if m.spec.contains_key(lk) {
            Some(
                "is a cell of the spec: make it first, in a run of its own, then the rest with it as their look",
            )
        } else if editor::picked_picture(run, lk).is_none() {
            Some("has no candidate in the run folder: a look is a pose that has a picture")
        } else {
            None
        };
        if let Some(why) = why {
            problems.push(format!("--look {lk} {why}"));
            look = None;
        }
    }
    // A look sentence that names his look features needs them.
    if look.is_some()
        && l.theme
            .refs
            .get("look")
            .is_some_and(|t| t.contains(layers::LOOK_FEATURES))
        && l.characters
            .get(m.character)
            .is_none_or(|c| c.look_features.trim().is_empty())
    {
        problems.push(format!(
            "the theme's look sentence names {}'s look features and he has none: give --look-features \"hat, face, colours\"",
            m.character
        ));
    }
    let only_scene = (l.scenes.len() == 1)
        .then(|| l.scenes.keys().next().cloned())
        .flatten();
    let mut cells = Vec::new();
    for (cell, s) in m.spec {
        let mut p = Planned {
            cell: cell.clone(),
            parts: 1,
            refs: Vec::new(),
            look: None,
            prompt_chars: 0,
            limit,
            credits,
            bank: None,
            problems: Vec::new(),
            notes: Vec::new(),
            prompt: String::new(),
            own: layers::Own::default(),
        };
        if !in_sheets(run, cell) {
            p.problems
                .push("the run's sheets have no cell of that name".to_owned());
            cells.push(p);
            continue;
        }
        if making(cell) {
            p.problems.push("is being made now".to_owned());
        }
        // The bank its fit goes under, as APPROVE decides it. A pose
        // with none to go under is not made: it could not be fitted.
        if let Some(copy) = &copy {
            match editor::pose_bank_for(run, copy, cell, m.board, m.character, said) {
                Ok(k) => p.bank = k,
                Err(e) => p.problems.push(e),
            }
        }
        // An approved pose is locked, unless the call says to redo it.
        let rec = pose::read(run, cell).map(|mut r| {
            r.approved &= !m.redo;
            r
        });
        // A cell that is another character's pose stays his: making it as
        // this one would move its record over (GitHub issue 144: AD05,
        // bluehoop's, made again as redhoop by mistake, was then shown and
        // fitted as redhoop's). The pose editor's CHARACTER moves a pose.
        if let Some(other) = rec
            .as_ref()
            .and_then(|r| r.layers.as_ref())
            .map(|p| p.character.as_str())
            .filter(|c| !c.is_empty() && *c != m.character)
        {
            p.problems.push(format!(
                "{cell} is {other}'s pose, not {}'s: making it as {} would move it to him. If it is his, choose {} as its CHARACTER in the pose editor first",
                m.character, m.character, m.character
            ));
        }
        p.parts = editor::pose_parts(run, cell)
            .0
            .as_array()
            .map_or(1, |a| a.len().max(1));
        // His kept look, where the call names none (the owner's pick in
        // the editor's CHARACTER section): never the pose itself.
        p.look = look.map(str::to_owned).or_else(|| {
            l.characters
                .get(m.character)
                .map(|c| c.look.trim().to_owned())
                .filter(|k| !k.is_empty() && k != cell && editor::picked_picture(run, k).is_some())
        });
        let scene = s
            .scene
            .clone()
            .or_else(|| m.scene.map(str::to_owned))
            .or_else(|| {
                rec.as_ref()
                    .and_then(|r| r.layers.as_ref())
                    .map(|p| p.scene.clone())
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| only_scene.clone());
        if scene.is_none() && !l.scenes.is_empty() {
            p.problems.push(format!(
                "the theme keeps {} scenes ({}): say which with --scene NAME",
                l.scenes.len(),
                l.scenes.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        p.own = layers::Own {
            pose: Some(s.pose.clone()),
            extra: Some(s.extra.clone()),
            game_draws: Some(s.game_draws.clone()),
            off: Some(s.off.clone()),
            replace: None,
            scene,
            character: Some(m.character.to_owned()),
        };
        p.notes
            .extend(crate::theme_pose_facts::out_of_frame(&format!(
                "{} {}",
                s.pose, s.extra
            )));
        p.notes.extend(
            editor::pose_thumb(run, cell)
                .and_then(|b| gp_theme::pix::Rgba::from_png(&b).ok())
                .and_then(|i| crate::theme_pose_facts::whites(&i)),
        );
        let want = wanted(p.look.as_deref());
        p.refs = editor::pose_sent_set(run, cell, Some((true, p.look.as_deref())));
        p.credits = credits + rw::reference_credits(&model, p.refs.len());
        if p.refs != want {
            p.problems.push(format!(
                "its call would send {}, and the rule gives it {}: set its references in the pose editor",
                p.refs.join(", "),
                want.join(", ")
            ));
        }
        match layers::with_own(&l, rec, cell, &p.own) {
            Ok(r) => {
                let own = r.layers.unwrap_or_default();
                p.prompt = layers::compose(&l, &own, &p.refs).text;
                p.prompt_chars = p.prompt.chars().count();
                if p.prompt.trim().is_empty() {
                    p.problems.push("its prompt is empty".to_owned());
                }
                // A ground that is not magenta, and words that still say
                // magenta: the picture sent and the words would differ.
                if ground != magenta && p.prompt.to_lowercase().contains(magenta) {
                    p.problems.push(format!(
                        "its prompt says magenta and {}'s ground is {ground}: where the theme's words name the background, write {{ground}} (prompts/theme.toml's global, in the pose editor's PROMPTS), and take magenta out of his own words",
                        m.character
                    ));
                }
                if p.prompt_chars > limit {
                    p.problems.push(format!(
                        "its prompt is {} characters and {model} takes {limit}",
                        p.prompt_chars
                    ));
                }
                let dangling = pose::dangling(&p.prompt, &p.refs);
                if !dangling.is_empty() {
                    p.problems.push(format!(
                        "its prompt names {} and the call does not send {}",
                        dangling
                            .iter()
                            .map(|t| format!("@{t}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        if dangling.len() == 1 { "it" } else { "them" }
                    ));
                }
            }
            Err(e) => p.problems.push(e),
        }
        cells.push(p);
    }
    Plan {
        model,
        cells,
        problems,
        saves_layer,
        saves_features,
        saves_bank,
        saves_ground,
        copy,
    }
}

/// The plan's writes, through the functions the pose editor's routes
/// call: `prompts/save` for the character's layer, then `CELL/own` and
/// `CELL/refs` for each pose.
fn write(run: &Path, m: &Make, plan: &Plan) -> Result<(), String> {
    if let (true, Some(d)) = (plan.saves_layer, m.describe) {
        let key = format!("character:{}", m.character);
        layers::save(run, &key, d, "person")?;
        layers::set_draft(run, &key, None, None)?;
    }
    if let (true, Some(f)) = (plan.saves_features, m.look_features) {
        let key = format!("character:{}:look_features", m.character);
        layers::save(run, &key, f, "person")?;
        layers::set_draft(run, &key, None, None)?;
    }
    if let Some(k) = plan.saves_bank {
        layers::set_bank(run, m.character, k)?;
    }
    if let Some(g) = &plan.saves_ground {
        layers::set_ground(run, m.character, g)?;
    }
    for c in &plan.cells {
        if m.redo
            && let Some(mut r) = pose::read(run, &c.cell).filter(|r| r.approved)
        {
            r.approved = false;
            pose::write(run, &r)?;
        }
        layers::set_own(run, &c.cell, &c.own)?;
        editor::pose_refs_change(run, &c.cell, &json!({"outline": true, "look": c.look}))?;
    }
    Ok(())
}

/// The pose editor as the command asks it: the running gp serve, or the
/// routes themselves in a test.
pub(crate) trait Editor: Sync {
    /// `GET api/poses/CELL`: the pose as the editor shows it.
    fn pose(&self, cell: &str) -> Result<Value, String>;
    /// `POST api/poses/CELL/generate` with no model named: one paid call
    /// on the run's own model, started in the editor's process.
    fn generate(&self, cell: &str) -> Result<Value, String>;
}

/// The running gp serve of the home, over HTTP on this machine.
struct Serve {
    port: u16,
    game: String,
    theme: String,
}

impl Serve {
    fn call(&self, method: &str, rest: &str, body: Option<&Value>) -> Result<Value, String> {
        let path = format!(
            "/mechanic/{}/api/poses/{rest}?look={}",
            self.game, self.theme
        );
        let body = body.map(Value::to_string);
        let at = format!("gp serve on port {}", self.port);
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.port))
            .map_err(|e| format!("{at} does not answer: {e}"))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
            self.port
        );
        if let Some(b) = &body {
            req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                b.len()
            ));
        }
        req.push_str("\r\n");
        req.push_str(body.as_deref().unwrap_or(""));
        s.write_all(req.as_bytes())
            .map_err(|e| format!("{at}: {e}"))?;
        let mut reply = Vec::new();
        s.read_to_end(&mut reply)
            .map_err(|e| format!("{at}: {e}"))?;
        let cut = reply
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| format!("{at} gave no HTTP reply"))?;
        let status: u16 = String::from_utf8_lossy(&reply[..cut])
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("{at} gave no HTTP status"))?;
        let v: Value = serde_json::from_slice(&reply[cut + 4..]).unwrap_or(Value::Null);
        if status != 200 {
            return Err(v["error"].as_str().map_or_else(
                || format!("{at} answered HTTP {status}"),
                |e| format!("{e} (HTTP {status})"),
            ));
        }
        Ok(v)
    }
}

impl Editor for Serve {
    fn pose(&self, cell: &str) -> Result<Value, String> {
        self.call("GET", cell, None)
    }

    fn generate(&self, cell: &str) -> Result<Value, String> {
        self.call(
            "POST",
            &format!("{cell}/generate"),
            Some(&json!({"models": []})),
        )
    }
}

/// The port of the gp serve that runs for the home, when one does: the
/// one whose heartbeat is fresh, by the file it keeps of itself.
fn serve_port(home: &Path) -> Option<u16> {
    let pid = crate::serve::other_server(
        &crate::trouble::beats(home),
        u64::from(std::process::id()),
        gp_mcp::proc::alive_since,
    )?;
    let own: Value = std::fs::read(crate::serve::reload::file(home, pid as u32))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())?;
    own["port"].as_u64().and_then(|p| u16::try_from(p).ok())
}

/// One pose as it came out of its call.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Made {
    pub cell: String,
    /// `done`, `failed` (with why), `refused` (the editor started no
    /// call) or `unknown` (the editor stopped answering).
    pub state: String,
    pub why: Option<String>,
    /// The candidate the call added.
    pub sha256: Option<String>,
    pub round: Option<u64>,
    /// The share of the original's outline it keeps.
    pub outline: Option<f64>,
    /// The references the call sent, as the candidate's line records.
    pub refs: Vec<String>,
}

fn candidates(v: &Value) -> &[Value] {
    v["candidates"].as_array().map_or(&[], Vec::as_slice)
}

/// One pose made: GENERATE, then the pose asked for every `poll` until
/// it is no longer being made, for at most `patience`.
fn make_one(ed: &dyn Editor, cell: &str, poll: Duration, patience: Duration) -> Made {
    let mut made = Made {
        cell: cell.to_owned(),
        state: "refused".to_owned(),
        why: None,
        sha256: None,
        round: None,
        outline: None,
        refs: Vec::new(),
    };
    let before = match ed.pose(cell) {
        Ok(v) => candidates(&v).len(),
        Err(e) => {
            made.why = Some(e);
            return made;
        }
    };
    if let Err(e) = ed.generate(cell) {
        made.why = Some(e);
        return made;
    }
    let start = Instant::now();
    let mut last_error = None;
    let v = loop {
        std::thread::sleep(poll);
        match ed.pose(cell) {
            // Ended when the editor says a state other than making. A
            // reply with no state was read while the state's file was
            // being written, and ends the wait only with a new candidate.
            Ok(v)
                if v["making"]["state"]
                    .as_str()
                    .map_or(candidates(&v).len() > before, |s| s != "making") =>
            {
                break Some(v);
            }
            Ok(_) => last_error = None,
            Err(e) => last_error = Some(e),
        }
        if start.elapsed() > patience {
            break None;
        }
    };
    let Some(v) = v else {
        made.state = "unknown".to_owned();
        made.why = Some(last_error.unwrap_or_else(|| {
            format!(
                "still being made after {} minutes: look at it in the pose editor",
                patience.as_secs() / 60
            )
        }));
        return made;
    };
    // Asked once more: a reply reads the pose's candidates before its
    // state, so the one that first says the call ended can list the
    // candidates as they were a moment before it did.
    let v = ed.pose(cell).unwrap_or(v);
    made.state = v["making"]["state"].as_str().unwrap_or("done").to_owned();
    made.why = v["making"]["why"].as_str().map(str::to_owned);
    let all = candidates(&v);
    if let Some(c) = all.last().filter(|_| all.len() > before) {
        made.sha256 = c["sha256"].as_str().map(str::to_owned);
        made.round = c["round"].as_u64();
        made.outline = c["outline"].as_f64();
        made.refs = c["refs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect();
    } else if made.state == "done" {
        made.state = "failed".to_owned();
        made.why = Some("the call ended and added no candidate".to_owned());
    }
    made
}

/// Every pose made, at most [`AT_ONCE`] at a time, in the order given.
pub(crate) fn make_all(
    ed: &dyn Editor,
    cells: &[String],
    poll: Duration,
    patience: Duration,
) -> Vec<Made> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<Made>>> = Mutex::new(vec![None; cells.len()]);
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(cells.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(cell) = cells.get(i) else { break };
                    let made = make_one(ed, cell, poll, patience);
                    eprintln!("{}", made_line(&made));
                    out.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)[i] = Some(made);
                }
            });
        }
    });
    out.into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_iter()
        .flatten()
        .collect()
}

fn made_line(m: &Made) -> String {
    let mut l = format!("{}  {}", m.cell, m.state);
    if let Some(s) = &m.sha256 {
        l.push_str(&format!("  {}", pose::sha12(s)));
    }
    if let Some(r) = m.round {
        l.push_str(&format!("  round {r}"));
    }
    if let Some(o) = m.outline {
        l.push_str(&format!("  outline {o:.3}"));
    }
    if !m.refs.is_empty() {
        l.push_str(&format!("  sent {}", m.refs.join(", ")));
    }
    if let Some(w) = &m.why {
        l.push_str(&format!("  {w}"));
    }
    l
}

/// The plan as lines: each pose with its references, its prompt's length
/// and its credits, then the total.
fn plan_text(m: &Make, plan: &Plan) -> String {
    let mut t = format!(
        "{} {}, character {}: {} pose{} on {}\n",
        m.game,
        m.theme,
        m.character,
        plan.cells.len(),
        if plan.cells.len() == 1 { "" } else { "s" },
        if plan.model.is_empty() {
            "no model"
        } else {
            &plan.model
        }
    );
    for c in &plan.cells {
        let mut sends = c.refs.join(", ");
        if let Some(l) = &c.look {
            sends.push_str(&format!(" ({l}'s picture)"));
        }
        t.push_str(&format!(
            "  {}  {}  sends {}  prompt {} of {} characters  {} credits{}\n",
            c.cell,
            if c.parts >= 2 {
                format!("{} parts", c.parts)
            } else {
                "one picture".to_owned()
            },
            if sends.is_empty() { "nothing" } else { &sends },
            c.prompt_chars,
            c.limit,
            c.credits,
            c.bank
                .map_or_else(String::new, |k| format!("  fitted under colour bank {k}"))
        ));
    }
    let total = plan.credits();
    t.push_str(&format!(
        "{} call{}, {total} credits ({}) by gp's estimate\n",
        plan.cells.len(),
        if plan.cells.len() == 1 { "" } else { "s" },
        crate::theme_generate::dollars(total)
    ));
    t
}

fn plan_json(m: &Make, run: &Path, plan: &Plan) -> Value {
    let total = plan.credits();
    json!({
        "game": m.game,
        "theme": m.theme,
        "character": m.character,
        "run": run,
        "model": plan.model,
        "cells": plan.cells,
        "saves_layer": plan.saves_layer,
        "saves_features": plan.saves_features,
        "saves_bank": plan.saves_bank,
        "saves_ground": plan.saves_ground,
        "to_make": plan.cells.len(),
        "credits": total,
        "dollars": f64::from(total) * rw::DOLLARS_PER_CREDIT,
        "problems": plan.all_problems(),
    })
}

/// The fit of each pose, as the next steps say it: one command for the
/// poses of each colour bank, with `--bank K` when a pose goes under one
/// (GitHub issue 137), and the cells it is for.
fn fit_steps(run: &Path, plan: &Plan) -> Vec<(String, Vec<String>)> {
    let args = editor::enhance_args(run).ok();
    let game = args
        .as_ref()
        .map_or_else(|| "GAMEPATH".to_owned(), |a| a.game.display().to_string());
    let copy = plan
        .copy
        .as_ref()
        .map_or_else(|| "THEMECOPY".to_owned(), |p| p.display().to_string());
    let mut by_bank: BTreeMap<Option<u8>, Vec<String>> = BTreeMap::new();
    for c in &plan.cells {
        by_bank.entry(c.bank).or_default().push(c.cell.clone());
    }
    by_bank
        .into_iter()
        .map(|(bank, cells)| {
            (
                format!(
                    "gp theme fit {game} --sheets {} --large -o {copy} --only CELL{}",
                    run.join("sheets").display(),
                    bank.map_or_else(String::new, |k| format!(" --bank {k}"))
                ),
                cells,
            )
        })
        .collect()
}

/// The steps after a run, as the command prints them: the sheet, each
/// cell fitted into the theme's working copy, then the landing.
pub(crate) fn next_steps(run: &Path, m: &Make, plan: &Plan) -> String {
    let cells: Vec<String> = plan.cells.iter().map(|c| c.cell.clone()).collect();
    let cells = cells.as_slice();
    let mut t = format!(
        "Next:\n  gp theme pose sheet {} {} {} -o FILE.png, and look at each pose beside its original.\n",
        m.game,
        m.theme,
        cells.join(" ")
    );
    for (fit, of) in fit_steps(run, plan) {
        t.push_str(&format!(
            "  {fit} for each of {}, so the game page shows it.\n",
            of.join(" ")
        ));
    }
    if plan.cells.iter().any(|c| c.bank.is_some()) {
        t.push_str("  The board shows the character's sprite codes in several colour banks, so each fit names his: a fit with no --bank would put the new picture in every bank.\n");
    }
    t.push_str(&format!(
        "  Work in the theme itself, with no preview theme.\n  After the owner approves: gp theme pose land {} {} --write and the git commands it prints, then the theme's pictures into the games repo and a commit (skill character-poses, step 9).\nNothing is approved: the owner picks.\n",
        m.game, m.theme
    ));
    t
}

fn stopped(mut json: Value, mut text: String, problems: &[String], wrote: bool) -> Outcome {
    text.push_str(&format!(
        "Stopped before paying, {}:\n",
        if wrote {
            "with the poses' words and references written"
        } else {
            "and nothing was written"
        }
    ));
    for p in problems {
        text.push_str(&format!("  {p}\n"));
    }
    json["problems"] = json!(problems);
    json["written"] = json!(wrote);
    json["sent"] = json!(false);
    Outcome {
        json,
        text,
        exit: 1,
    }
}

/// How the paid part of a run goes: who is asked, how often and for how
/// long.
pub(crate) struct Paid<'a> {
    pub editor: &'a dyn Editor,
    pub poll: Duration,
    pub patience: Duration,
}

/// The whole command on a run folder. With no `paid` it is a dry run:
/// the plan, the first pose's whole prompt, and nothing written or sent.
pub(crate) fn run_on(run: &Path, m: &Make, paid: Option<&Paid>) -> Outcome {
    // A pose is being made when the editor says so. With no editor to
    // ask, none is: only the editor's process makes one.
    let making = |cell: &str| {
        paid.is_some_and(|p| {
            p.editor
                .pose(cell)
                .is_ok_and(|v| v["making"]["state"] == "making")
        })
    };
    let plan = plan(run, m, &making);
    let mut json = plan_json(m, run, &plan);
    let mut text = plan_text(m, &plan);
    let problems = plan.all_problems();
    let Some(paid) = paid else {
        if plan.saves_layer {
            text.push_str(&format!(
                "would save the character's layer, character:{}\n",
                m.character
            ));
        }
        if plan.saves_features {
            text.push_str(&format!(
                "would save his look features, character:{}:look_features\n",
                m.character
            ));
        }
        if let Some(k) = plan.saves_bank {
            text.push_str(&format!(
                "would keep colour bank {k} for {}, for the fit of his poses\n",
                m.character
            ));
        }
        if let Some(g) = &plan.saves_ground {
            text.push_str(&format!(
                "would keep the ground {g} for {}: his poses are sent and drawn on flat {g}\n",
                m.character
            ));
        }
        if let Some(c) = plan.cells.iter().find(|c| !c.prompt.is_empty()) {
            text.push_str(&format!(
                "\nThe prompt {} would send:\n{}\n\n",
                c.cell, c.prompt
            ));
            json["first_prompt"] = json!({"cell": c.cell, "prompt": c.prompt});
        }
        if plan.cells.iter().any(|c| !c.notes.is_empty()) {
            text.push_str("To check against each original before paying (these stop nothing):\n");
            for c in &plan.cells {
                for n in &c.notes {
                    text.push_str(&format!("  {}: {n}\n", c.cell));
                }
            }
        }
        if !problems.is_empty() {
            text.push_str("Problems, and no paid run starts until they are fixed:\n");
            for p in &problems {
                text.push_str(&format!("  {p}\n"));
            }
        }
        text.push_str("dry run: nothing sent, nothing written\n");
        json["dry_run"] = json!(true);
        json["written"] = json!(false);
        json["sent"] = json!(false);
        return Outcome {
            json,
            text,
            exit: u8::from(!problems.is_empty()),
        };
    };
    if !problems.is_empty() {
        return stopped(json, text, &problems, false);
    }
    if let Err(e) = write(run, m, &plan) {
        return stopped(json, text, &[e], true);
    }
    // Each pose read back from the editor that will make it, and held
    // against the plan.
    let mut differs = Vec::new();
    for c in &plan.cells {
        let v = match paid.editor.pose(&c.cell) {
            Ok(v) => v,
            Err(e) => {
                differs.push(format!("{}: {e}", c.cell));
                continue;
            }
        };
        let mut bad = |why: String| differs.push(format!("{}: the pose editor {why}", c.cell));
        if v["approved"] == true {
            bad("says it is approved".to_owned());
        }
        if v["making"]["state"] == "making" {
            bad("says it is being made".to_owned());
        }
        if v["refs"] != json!(c.refs) {
            bad(format!(
                "would send {}, and the plan is {}",
                v["refs"],
                json!(c.refs)
            ));
        }
        if v["dangling"].as_array().is_some_and(|d| !d.is_empty()) {
            bad(format!(
                "says the prompt names references the call does not send: {}",
                v["dangling"]
            ));
        }
        if v["layered"]["character"] != json!(m.character) {
            bad(format!("has it as a pose of {}", v["layered"]["character"]));
        }
        if layers::plain(v["prompt"].as_str().unwrap_or("")) != layers::plain(&c.prompt) {
            bad("composes another prompt than the plan's: is it gp serve of this home?".to_owned());
        }
    }
    if !differs.is_empty() {
        return stopped(json, text, &differs, true);
    }
    let cells: Vec<String> = plan.cells.iter().map(|c| c.cell.clone()).collect();
    let made = make_all(paid.editor, &cells, paid.poll, paid.patience);
    for m in &made {
        text.push_str(&made_line(m));
        text.push('\n');
    }
    let failed = made.iter().filter(|m| m.state != "done").count();
    text.push_str(&format!("{} made, {failed} not\n", made.len() - failed));
    text.push_str(&next_steps(run, m, &plan));
    json["made"] = json!(made);
    json["written"] = json!(true);
    json["sent"] = json!(true);
    let mut next = vec![format!(
        "gp theme pose sheet {} {} {} -o FILE.png",
        m.game,
        m.theme,
        cells.join(" ")
    )];
    next.extend(fit_steps(run, &plan).into_iter().map(|(fit, _)| fit));
    next.push(format!("gp theme pose land {} {} --write", m.game, m.theme));
    json["next"] = json!(next);
    Outcome {
        json,
        text,
        exit: u8::from(failed > 0),
    }
}

/// `gp theme pose make`.
pub(crate) fn run(paths: &Paths, m: &Make, dry_run: bool, yes: bool) -> Result<Outcome> {
    for (what, name) in [
        ("game", m.game),
        ("theme", m.theme),
        ("character", m.character),
    ] {
        if name.is_empty() || pose::safe(name) != name {
            bail!("{name:?} is no {what}'s name");
        }
    }
    let run = pose::run_dir(&paths.home, m.game, m.theme);
    // Where APPROVE would fit these poses and the board's colour banks,
    // both read as its route reads them.
    let (copy, board) = editor::approve_target(paths, m.game, m.theme);
    let m = &Make {
        copy: copy.as_deref(),
        board: board.as_ref(),
        ..*m
    };
    if dry_run {
        // A dry run makes no run folder from the theme's source: that
        // would be a write.
        if !std::fs::exists(&run).unwrap_or(false) {
            bail!(
                "{} is not there: no run of that theme in this home. A dry run writes nothing, so it does not make one from the theme's source; gp theme pose show {} {} CELL does",
                run.display(),
                m.game,
                m.theme
            );
        }
        return Ok(run_on(&run, m, None));
    }
    // A paid run: the yes first, as gp theme generate holds it.
    crate::theme_generate::may_ask(yes, std::io::stdin().is_terminal(), &|k| {
        std::env::var_os(k)
    })?;
    let Some(port) = serve_port(&paths.home) else {
        bail!(
            "no gp serve runs for this home ({}), and a pose's call is made by the running gp serve: it keeps the table of the poses being made and the run folder's lock. Start gp serve and run this again. Nothing was written and nothing was sent",
            paths.home.display()
        );
    };
    let seeded = crate::theme_pose::seeded(paths, m.game, m.theme, None);
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    let serve = Serve {
        port,
        game: m.game.to_owned(),
        theme: m.theme.to_owned(),
    };
    if !yes {
        // A person at a terminal: the plan, then their yes.
        let dry = run_on(&run, m, None);
        eprint!("{}", dry.text);
        if dry.exit != 0 {
            bail!("the plan has problems, and nothing was sent");
        }
        eprint!(
            "Spend about {} credits ({})? Type yes: ",
            dry.json["credits"],
            crate::theme_generate::dollars(dry.json["credits"].as_u64().unwrap_or(0) as u32)
        );
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .context("reading the yes")?;
        if line.trim() != "yes" {
            bail!("not confirmed; nothing was written and nothing was spent");
        }
    }
    let mut o = run_on(
        &run,
        m,
        Some(&Paid {
            editor: &serve,
            poll: Duration::from_secs(5),
            patience: Duration::from_secs(30 * 60),
        }),
    );
    if let Some(s) = seeded {
        o.text.push_str(&s.words());
        o.text.push('\n');
        o.json["seeded"] = json!(s);
    }
    Ok(o)
}

#[cfg(test)]
mod tests;
