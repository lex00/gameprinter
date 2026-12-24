//! What `run_preview` plays and draws (docs/mcp.md, "run_preview"): the
//! copy with its own hook code, and its last frame in the look the page
//! shows it in (GitHub issue 369).

use std::cell::OnceCell;
use std::path::Path;

use gp_interp::{Bundle, Interp, Lifted};
use gp_look::shown::{LookShown, look_dir, looks_in};
use gp_model::Model;
use gp_module::ModuleRuntime;
use gp_present::looks::ORIGINAL;
use gp_runtime::{Event, InputFrame, Runtime};
use gp_sim::{Spec, World};
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Config;
use crate::tools::value_json;

/// The longest side of a picture a reply carries, in pixels.
const MOST: u32 = 1536;

/// A run of a copy: in gp's interpreter, or through the game's module when
/// it has hook code of its own.
pub enum Run {
    Native(Box<Interp>),
    Module(Box<Hosted>),
}

/// A run through a game's module, its world read back when it is asked for.
pub struct Hosted {
    rt: ModuleRuntime,
    spec: Spec,
    world: OnceCell<World>,
}

/// The hooks a run goes without, and why.
pub struct NotRun {
    pub hooks: Vec<String>,
    pub why: String,
}

impl Run {
    /// The copy in `dir` at power-on. A game package's hooks run in the
    /// module `gp game build --tuning` makes of them, which is the one PLAY
    /// uses; the hooks gp itself links run in gp. When neither has them the
    /// model plays without, and the answer names them.
    pub fn open(
        config: &Config,
        dir: &Path,
        model: &Model,
        lifted: Lifted,
    ) -> Result<(Self, Option<NotRun>), String> {
        let interp = Interp::load(model, &lifted)?;
        if interp.ext_hooks().is_empty() {
            return Ok((Self::Native(Box::new(interp)), None));
        }
        let why = if dir.join("package.toml").is_file() {
            match hosted(config, dir, model, lifted, interp.spec()) {
                Ok(h) => return Ok((Self::Module(Box::new(h)), None)),
                Err(e) => e,
            }
        } else {
            "the copy has no package.toml naming its hook crate".to_owned()
        };
        let interp = if dir.join("package.toml").is_file() {
            interp
        } else {
            let exts = gp_exts::registry(&interp.spec().name).0;
            interp.with_exts(std::sync::Arc::new(exts))
        };
        let hooks: Vec<String> = interp.ext_hooks().iter().map(|h| (*h).into()).collect();
        let not = (!hooks.is_empty()).then_some(NotRun { hooks, why });
        Ok((Self::Native(Box::new(interp)), not))
    }

    pub fn spec(&self) -> &Spec {
        match self {
            Self::Native(i) => i.spec(),
            Self::Module(h) => &h.spec,
        }
    }

    pub fn world(&self) -> Result<&World, String> {
        match self {
            Self::Native(i) => Ok(i.world()),
            Self::Module(h) => {
                if h.world.get().is_none() {
                    let w = World::from_canonical(&h.spec, &h.rt.canonical_state())
                        .map_err(|e| format!("the module's state doesn't read: {e}"))?;
                    let _ = h.world.set(w);
                }
                h.world.get().ok_or_else(|| "no world".into())
            }
        }
    }

    pub fn step(&mut self, f: &InputFrame) -> Result<Vec<Event>, String> {
        match self {
            Self::Native(i) => i.step(std::slice::from_ref(f)),
            Self::Module(h) => {
                h.world = OnceCell::new();
                h.rt.step(std::slice::from_ref(f))
            }
        }
    }

    pub fn frame(&self) -> u64 {
        match self {
            Self::Native(i) => i.frame(),
            Self::Module(h) => h.rt.frame(),
        }
    }

    pub fn state_hash(&self) -> u64 {
        match self {
            Self::Native(i) => i.state_hash(),
            Self::Module(h) => h.rt.state_hash(),
        }
    }

    /// The values at `paths`; `*` is every value, and no path is the small
    /// set of [`small`].
    pub fn read(&self, paths: &[String]) -> Result<Value, String> {
        let (spec, world) = (self.spec(), self.world()?);
        let mut out = serde_json::Map::new();
        if paths.is_empty() {
            return Ok(Value::Object(small(spec, world).0));
        }
        let view = gp_interp::state::View::new(spec, world);
        for p in paths {
            if p == "*" {
                for (p, v) in gp_interp::state::leaves(spec, world) {
                    out.insert(gp_model::path::display(&p), value_json(&v));
                }
                continue;
            }
            for e in view.query(p).map_err(|e| format!("`{p}`: {e}"))? {
                out.insert(e.path, value_json(&e.value));
            }
        }
        Ok(Value::Object(out))
    }

    /// What a read with no paths leaves out, in words; None when nothing.
    pub fn left_out(&self) -> Result<Option<String>, String> {
        let (_, left, kinds) = small(self.spec(), self.world()?);
        Ok((left > 0).then(|| {
            format!(
                "the counters, the rules' states, the level and the player; {left} more values are left out. Ask for them with paths: entities.KIND[0] is one body, entities.KIND[*].x a field of each, * every value. The other bodies, by KIND: {}",
                if kinds.is_empty() { "none".to_owned() } else { kinds.join(", ") }
            )
        }))
    }
}

/// The module of the package in `dir`, started on the model.
fn hosted(
    config: &Config,
    dir: &Path,
    model: &Model,
    lifted: Lifted,
    spec: &Spec,
) -> Result<Hosted, String> {
    let args = [
        "game".as_ref(),
        "build".as_ref(),
        dir.as_os_str(),
        "--tuning".as_ref(),
    ];
    let (_, v) = crate::run_gp(config, &args)?;
    let file = v["module"]
        .as_str()
        .ok_or_else(|| format!("gp game build named no module: {v}"))?;
    let wasm = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let rt = ModuleRuntime::load(&wasm, &Bundle::new(model, lifted).to_bytes())?;
    if rt.spec_digest()? != gp_sim::save::spec_digest(spec) {
        return Err("the module compiles this model to another spec than this gp does".into());
    }
    Ok(Hosted {
        rt,
        spec: spec.clone(),
        world: OnceCell::new(),
    })
}

/// A state's small part, how many values it leaves out, and the kinds of
/// the bodies left out with how many of each: the frame, the level, the
/// counters, each rule's state and time, and the player's own values.
fn small(spec: &Spec, world: &World) -> (serde_json::Map<String, Value>, usize, Vec<String>) {
    let player = |k: usize| spec.kinds.role_of(k) == Some(gp_sim::spec::Role::Player);
    let players: Vec<String> = spec
        .kinds
        .names()
        .enumerate()
        .filter(|(k, _)| player(*k))
        .map(|(_, n)| format!("entities.{n}["))
        .collect();
    let mut out = serde_json::Map::new();
    let mut left = 0;
    for (p, v) in gp_interp::state::leaves(spec, world) {
        let name = gp_model::path::display(&p);
        let rule = name.starts_with("rules.") && !name.contains(".states.");
        if name == "frame"
            || name == "level"
            || rule
            || name.starts_with("counters.")
            || players.iter().any(|p| name.starts_with(p.as_str()))
        {
            out.insert(name, value_json(&v));
        } else {
            left += 1;
        }
    }
    let kinds = spec
        .kinds
        .names()
        .enumerate()
        .filter(|(k, _)| !player(*k))
        .filter_map(|(k, n)| {
            let many = world.bodies.iter().filter(|b| b.kind == k).count();
            (many > 0).then(|| format!("{n} ({many})"))
        })
        .collect();
    (out, left, kinds)
}

/// The last frame being drawn: in a large-art look, or as the
/// presentation's own pictures (a theme of theme.toml's, or the game's).
pub struct Drawing {
    how: How,
    /// The look drawn, by its name in `themes/`, or `original`.
    pub look: String,
    /// What the picture goes without.
    pub notes: Vec<String>,
}

enum How {
    Look(Box<LookShown>),
    Own {
        present: Box<gp_present::Present>,
        pics: Vec<Option<gp_present::raster::Image>>,
        anim: Box<gp_present::Animator>,
    },
}

/// The names `theme` takes for the copy in `dir`.
fn themes(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir.join("themes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| look_dir(&e.path()).is_some() || gp_theme::same_as::is_theme_dir(&e.path()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out.push(ORIGINAL.to_owned());
    out
}

/// Refuses a `theme` the copy in `dir` hasn't got, naming those it has.
pub fn check_theme(dir: &Path, theme: Option<&str>) -> Result<(), String> {
    let has = themes(dir);
    match theme {
        Some(t) if !has.iter().any(|h| h == t) => Err(format!(
            "the copy has no theme `{t}`; it has: {}",
            has.join(", ")
        )),
        _ => Ok(()),
    }
}

impl Drawing {
    /// The copy in `dir` drawn in `theme`, or with none named in the first
    /// large-art look of its `themes/`, or with none of those in the
    /// game's own pictures.
    pub fn open(
        dir: &Path,
        model: &Model,
        spec: &Spec,
        assets: &Path,
        theme: Option<&str>,
    ) -> Result<Self, String> {
        let folder = dir.join("themes");
        let looks = looks_in(&folder);
        let look = match theme {
            Some(t) => looks.iter().find(|(n, _)| n == t),
            None => looks.first(),
        };
        let own = gp_look::present::art(model, spec, assets)?;
        let mut notes = Vec::new();
        if let Some((name, at)) = look {
            if gp_look::board::names_board(model) {
                notes.push(format!(
                    "the theme {name} isn't drawn here over an arcade board's pictures"
                ));
            } else {
                let regions = gp_web_lift::regions(dir)?;
                match LookShown::open(at, &own, &regions, MOST) {
                    Ok(shown) => {
                        if shown.has_scenes() {
                            notes.push(
                                "the look's scenes, which the page plays over a held game, aren't drawn"
                                    .into(),
                            );
                        }
                        return Ok(Self {
                            how: How::Look(Box::new(shown)),
                            look: name.clone(),
                            notes,
                        });
                    }
                    Err(e) => notes.push(format!(
                        "the theme {name} can't be drawn, so these are the game's own pictures: {e}"
                    )),
                }
            }
        }
        let restyle = theme.filter(|t| *t != ORIGINAL && look.is_none());
        let art = match restyle {
            Some(t) => {
                let l = gp_look::looks::LookSpec::theme_for(&folder.join(t), &model.model.name)?;
                gp_look::present::art_themed(model, spec, assets, &l.theme)?
            }
            None => own,
        };
        if art.theme.overlay.is_some() || !art.present.emitters.is_empty() {
            notes.push("the overlay and the particles aren't drawn".into());
        }
        let pics = art
            .decoded()?
            .into_iter()
            .map(|p| {
                p.map(|i| gp_present::raster::Image {
                    w: i.width,
                    h: i.height,
                    px: i.pixels,
                })
            })
            .collect();
        Ok(Self {
            how: How::Own {
                present: Box::new(art.present),
                pics,
                anim: Box::new(gp_present::Animator::new()),
            },
            look: restyle.unwrap_or(ORIGINAL).to_owned(),
            notes,
        })
    }

    /// Follows a tick of `run`, which gave `events`.
    pub fn step(&mut self, run: &Run, events: &[Event]) -> Result<(), String> {
        let (spec, world) = (run.spec(), run.world()?);
        let events: Vec<gp_sim::Event> = events
            .iter()
            .filter_map(|e| {
                let k = spec.events.iter().position(|n| *n == e.kind)?;
                Some(gp_sim::Event {
                    frame: e.frame,
                    kind: gp_sim::spec::EventKind(k),
                    entity: e.entity.and_then(|i| usize::try_from(i).ok()),
                })
            })
            .collect();
        match &mut self.how {
            How::Look(l) => l.step(spec, world, &events),
            How::Own { present, anim, .. } => {
                anim.step(present, spec, world);
                anim.fired(present, spec, world, &events);
            }
        }
        Ok(())
    }

    /// The frame `run` stands at, as a PNG, with its width and height.
    pub fn frame(&mut self, run: &Run) -> Result<(Vec<u8>, [u32; 2]), String> {
        let (spec, world) = (run.spec(), run.world()?);
        let img = match &mut self.how {
            How::Look(l) => {
                let img = l.frame(spec, world);
                let missing = l.missing();
                if !missing.is_empty() {
                    self.notes
                        .push(format!("pictures not found: {}", missing.join(", ")));
                }
                img
            }
            How::Own {
                present,
                pics,
                anim,
            } => {
                let scene = anim.scene(present, spec, world);
                let f = gp_present::raster::draw(present, world, pics, &scene, &[], &[]);
                let mut img = Rgba::new(f.w, f.h);
                for (p, c) in img.pixels.iter_mut().zip(&f.rgb) {
                    *p = [c[0], c[1], c[2], 255];
                }
                img
            }
        };
        Ok((img.png(), [img.width, img.height]))
    }
}

/// The reply's words on hooks that didn't run.
pub fn not_run_json(n: &NotRun) -> Value {
    json!({
        "hooks": n.hooks,
        "why": n.why,
        "so": "their bodies stand still or do only what the model text says",
    })
}
