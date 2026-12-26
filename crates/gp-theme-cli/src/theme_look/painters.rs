//! `gp theme look painters`: a game's own theme painted by both of gp's
//! painters, the page's (scripts/web/page/art-depth.js, on the canvas of a
//! real browser) and the tools' (`gp_look::paint`), and how far apart they
//! are (GitHub issue 397; docs/formats/format-v1.md, "The two painters").
//!
//! The tools' own check (`painters.test.mjs`) paints a made-up sprite, for
//! the tools repo knows no game. This one plays the game's own baselines
//! and takes frames of them. Each frame is worked out once, by the painter
//! the page runs as wasm (`gp_present::art::Painter`), and its draws are
//! handed to both. A picture the contract holds (one scaled, turned or
//! drawn by lines, and one drawn with no transform that is made at its box
//! times the scale: docs/formats/contract.md, "The painters") is painted
//! alone by each and held to the contract's two numbers, and so is the whole
//! frame (GitHub issue 405). In a frame over them every draw is painted
//! alone, and what else is apart is said. A picture drawn with no transform
//! at another size than its own is the theme's fault and `gp theme build
//! --check` holds it (GitHub issue 404): a frame with one is not held.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use base64::Engine as _;
use gp_cli_kit::chrome;
use gp_evidence::Paths;
use gp_evidence::input_log::InputLog;
use gp_interp::Bundle;
use gp_look::paint::{Pictures, draws};
use gp_present::art::stage::{Stage, StageSrc};
use gp_present::art::{ART_SUB, Art, ArtDraw, ArtFrame, ArtRules, Painter, Region, Src, cmp_holds};
use gp_present::looks::{LOOK_FILE, Look};
use gp_present::view::{SUB, Viewer};
use gp_present::{Animator, Present};
use gp_sim::{Event, Spec, World};
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;

/// The page's painter and the filter it makes pictures smaller with, as the
/// page has them.
const ART_DEPTH: &str = include_str!("../../../../scripts/web/page/art-depth.js");
const RESAMPLE: &str = include_str!("../../../../scripts/web/page/resample.js");
const HARNESS: &str = include_str!("painters.js");

/// What a picture is painted on when it is painted alone, the grey of the
/// tools' check.
const GREY: [u8; 3] = [90, 90, 90];

/// How long a game with no baseline is played, with nothing held.
const IDLE: usize = 300;

#[derive(clap::Args, Debug)]
pub struct PaintersArgs {
    /// The theme's folder (holding package.toml and theme/), or its theme/
    /// folder.
    dir: PathBuf,
    /// The game: its folder, or its name in the games checkout.
    #[arg(long)]
    game: PathBuf,
    /// Play this baseline: its name in the game's baselines/ folder, or a
    /// file. Repeat it for several (default: every one the game has, or 300
    /// frames with nothing held when it has none).
    #[arg(long, value_name = "NAME")]
    baseline: Vec<String>,
    /// How many frames of each run to paint, evenly spread, its last among
    /// them.
    #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u32).range(1..))]
    frames: u32,
    /// Paint these frames of each run instead, counted from 1. Example:
    /// --at 120,340
    #[arg(long, value_delimiter = ',', conflicts_with = "frames")]
    at: Vec<usize>,
    /// Canvas pixels to a game pixel, up to the theme's own scale (default:
    /// what the page draws it at).
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    scale: Option<u32>,
    /// The game's built module (default: built from this gp's kit).
    #[arg(long, value_name = "FILE")]
    module: Option<PathBuf>,
    /// Your ROM of the game (default: one under $GP_ROM_DIR the game
    /// accepts).
    #[arg(long)]
    rom: Option<PathBuf>,
    /// Chrome Headless Shell (default: the one in
    /// $GP_HOME/work/chrome-headless-shell, downloaded there the first
    /// time, about 100 MB).
    #[arg(long)]
    browser: Option<PathBuf>,
}

/// A look over a game, its state kept from tick to tick as the page keeps
/// it, giving each frame's draws and not its picture
/// (`gp_look::shown::LookShown` paints them; a test holds the two alike).
struct Shown {
    present: Present,
    art: Art,
    own: Vec<Option<Rgba>>,
    anim: Animator,
    viewer: Viewer,
    painter: Painter,
    /// The size of each of the theme's files, by its number.
    sizes: Vec<Option<(u32, u32)>>,
}

impl Shown {
    fn open(
        dir: &Path,
        game: &gp_look::present::Art,
        regions: &[Region],
        scale: Option<u32>,
    ) -> Result<Self> {
        let read = |f: &str| {
            let p = dir.join(f);
            std::fs::read_to_string(&p).with_context(|| p.display().to_string())
        };
        let said = |e: String| anyhow!("{}: {e}", dir.display());
        let look = Look::read(&read(LOOK_FILE)?).map_err(said)?;
        let file = look
            .art
            .ok_or_else(|| said(format!("its {LOOK_FILE} names no art file")))?;
        let present = game.present.clone();
        let rules = ArtRules::read(&read(&file)?).map_err(said)?;
        let mut art = Art::new(rules, &present).map_err(said)?;
        art.set_regions(&present, regions);
        for f in art.rules.typeface.fonts.clone() {
            let p = dir.join(&f.file);
            let bytes = std::fs::read(&p).with_context(|| p.display().to_string())?;
            let font = gp_present::font::Font::read(&bytes).map_err(said)?;
            art.set_font(&f.name, font).map_err(said)?;
        }
        let mut own = game.decoded().map_err(said)?;
        for n in art.stage_levels(&present) {
            if let Some(p) = own.get(n as usize).and_then(Option::as_ref) {
                art.build_stage(&present, n, p.width as usize, p.height as usize, &p.pixels)
                    .map_err(said)?;
            }
        }
        for sky in art.skies(&present) {
            if let Some(Some(p)) = own.get_mut(sky.pic as usize) {
                sky.clear(&mut p.pixels, p.width as usize);
            }
        }
        let most = art.rules.scale.max(1);
        let k = scale.unwrap_or_else(|| art.rules.drawn_scale().max(1));
        if k > most {
            bail!("the theme's own scale is {most}: --scale is 1 to {most}");
        }
        art.canvas = Some(k);
        let mut viewer = Viewer::default();
        viewer.options.sprite_limit &= art.rules.limit;
        let sizes = art
            .files
            .iter()
            .map(|f| Rgba::size_of(&dir.join(f)).ok())
            .collect();
        Ok(Self {
            sizes,
            present,
            art,
            own,
            anim: Animator::new(),
            viewer,
            painter: Painter::new(),
        })
    }

    /// A new run of the game begins.
    fn again(&mut self) {
        let options = self.viewer.options;
        self.anim = Animator::new();
        self.viewer = Viewer::default();
        self.viewer.options = options;
        self.painter = Painter::new();
    }

    fn scale(&self) -> u32 {
        self.art.canvas.unwrap_or(1)
    }

    fn step(&mut self, spec: &Spec, world: &World, events: &[Event]) {
        let p = &self.present;
        self.anim.step(p, spec, world);
        self.anim.fired(p, spec, world, events);
        let scene = self.anim.scene(p, spec, world);
        let gone = self.anim.dropped();
        if !gone.is_empty() {
            self.viewer.drop_bodies(gone);
            self.painter.drop_bodies(gone);
        }
        self.viewer.step(p, world, &scene);
        let fields = |i: usize, f: &str| gp_interp::state::body_field(spec, world, i, f);
        self.painter
            .step_by(&self.art, p, &scene, &holds(spec, world), &fields);
    }

    fn frame(&self, spec: &Spec, world: &World) -> ArtFrame {
        let p = &self.present;
        let scene = self.anim.scene(p, spec, world);
        let framed = self.viewer.frame(p, spec, world, &scene, SUB);
        let fields = |i: usize, f: &str| gp_interp::state::body_field(spec, world, i, f);
        let height = p.screen.visible()[3];
        let holds = holds(spec, world);
        self.painter
            .frame_by(&self.art, p, &framed, height, &holds, &fields)
    }

    /// What `d` is a picture of, in words.
    fn name(&self, d: &ArtDraw) -> String {
        let own = |n: u32| {
            self.present
                .pictures
                .get(n as usize)
                .map_or_else(|| n.to_string(), |p| p.file.clone())
        };
        match d.src {
            Src::Art(n) | Src::Part { art: n, .. } => self
                .art
                .files
                .get(n as usize)
                .cloned()
                .unwrap_or_else(|| format!("art file {n}")),
            Src::Own(n) => format!("the game's own {}", own(n)),
            Src::Tint(n, _) => format!("the game's own {} in a colour", own(n)),
            Src::Stage(n) => format!("the stage built over {}", own(n)),
            Src::Fill(_) => "a box of a colour".into(),
            Src::Backdrop => "the backdrop".into(),
            Src::Letter { ch, .. } => format!("the letter {ch:?}"),
        }
    }

    /// Whether `d` is a picture of the theme's drawn with no transform at
    /// another size than its own: the page smooths it and the tools take
    /// the nearest pixel, so it is to be made at its box times the scale
    /// (GitHub issue 404).
    fn off_size(&self, d: &ArtDraw) -> bool {
        let Src::Art(n) = d.src else {
            return false;
        };
        let k = i64::from(self.scale());
        let px = |v: i64| u32::try_from(v * k / ART_SUB).unwrap_or(0);
        let size = self.sizes.get(n as usize).copied().flatten();
        d.lines.is_empty()
            && d.slants.is_empty()
            && !self.turned(d)
            && size.is_some_and(|s| s != (px(d.w), px(d.h)))
    }

    /// Whether `d` has a transform that is one: not the identity on whole
    /// pixels, which is painted as a draw with none.
    fn turned(&self, d: &ArtDraw) -> bool {
        let k = i64::from(self.scale());
        let whole = |v: i64| v * k % ART_SUB == 0;
        let still = |t: [i64; 6]| {
            t == gp_present::place::IDENTITY && [d.x, d.y, d.w, d.h].into_iter().all(whole)
        };
        d.transform.is_some_and(|t| !still(t))
    }

    /// Whether the contract holds the painters on `d`: a picture of the
    /// theme's scaled, turned or drawn by lines, and one drawn with no
    /// transform at its own size, the look's pixels one to one
    /// (docs/formats/contract.md, "The painters"). One a look drawn under
    /// its own scale has the page make smaller first isn't: the tools have
    /// no such copy (gp_look::shown).
    fn held(&self, d: &ArtDraw) -> bool {
        let Src::Art(_) = d.src else {
            return false;
        };
        if !d.lines.is_empty() || !d.slants.is_empty() {
            return true;
        }
        self.scale() == self.art.rules.scale && !self.off_size(d)
    }

    /// Whether the contract holds the painters on the whole of `f`: at the
    /// look's own scale, where the page makes no picture smaller first, with
    /// no picture of the theme's at another size than its own.
    fn held_whole(&self, f: &ArtFrame) -> bool {
        self.scale() == self.art.rules.scale && !f.draws.iter().any(|d| self.off_size(d))
    }
}

/// A look's test of a counter by its name.
fn holds<'a>(spec: &'a Spec, world: &'a World) -> impl Fn(&str, &str, i64) -> bool + 'a {
    move |c, cmp, v| {
        let at = spec.counters.names().position(|n| n == c);
        at.and_then(|i| world.counters.get(i))
            .is_some_and(|x| cmp_holds(cmp, *x, v))
    }
}

/// A draw as the page's module gives it (`gp_web`'s `art_frame`, whose
/// words these are; a test holds the two alike).
fn page_draw(d: &ArtDraw) -> Value {
    let src = match d.src {
        Src::Own(i) => json!(["own", i]),
        Src::Art(i) => json!(["art", i]),
        Src::Tint(i, c) => json!(["tint", i, c]),
        Src::Fill(c) => json!(["fill", c]),
        Src::Stage(l) => json!(["stage", l]),
        Src::Backdrop => json!(["backdrop"]),
        Src::Letter {
            font,
            ch,
            size,
            color,
        } => json!(["letter", font, ch as u32, size, color]),
        Src::Part { art, part, whole } => json!(["part", art, part, whole]),
    };
    let mut v = vec![
        src,
        json!(d.x),
        json!(d.y),
        json!(d.w),
        json!(d.h),
        json!(d.flip_x),
        json!(d.flip_y),
        json!(d.alpha),
        json!(d.cut),
        json!(d.clip),
    ];
    if d.transform.is_some() || !d.lines.is_empty() || !d.slants.is_empty() {
        v.extend([json!(d.transform), json!(d.lines)]);
        if !d.slants.is_empty() {
            v.push(json!(d.slants));
        }
    }
    v.into()
}

/// A built stage as the page's `paintStage` takes it (`gp_web`'s
/// `art_stage`).
fn page_stage(st: &Stage) -> Value {
    let draws: Vec<Value> = st
        .draws
        .iter()
        .map(|d| {
            let src = match d.src {
                StageSrc::Piece(i) => json!(["piece", i]),
                StageSrc::Backdrop => json!(["backdrop"]),
            };
            json!([src, d.part, d.x, d.y, d.w, d.h, d.flip_x, d.shade, d.clip])
        })
        .collect();
    json!({"size": st.size, "scale": st.scale, "backdrop": st.backdrop, "draws": draws})
}

/// How far apart two pictures are, over the pixels either painted: a pixel
/// by the largest of its red, green and blue.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Apart {
    painted: u64,
    most: u8,
    sum: u64,
}

impl Apart {
    fn of(a: &Rgba, b: &Rgba, ground: [u8; 3]) -> Result<Self> {
        if (a.width, a.height) != (b.width, b.height) {
            bail!(
                "the painters' pictures aren't one size: {}x{} and {}x{}",
                a.width,
                a.height,
                b.width,
                b.height
            );
        }
        let mut m = Apart::default();
        for (p, q) in a.pixels.iter().zip(&b.pixels) {
            if p[..3] == ground && q[..3] == ground {
                continue;
            }
            let by = (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0);
            m.painted += 1;
            m.most = m.most.max(by);
            m.sum += u64::from(by);
        }
        Ok(m)
    }

    fn mean(&self) -> f64 {
        self.sum as f64 / self.painted.max(1) as f64
    }

    fn over(&self, c: &gp_contract::Painters) -> bool {
        u64::from(self.most) > u64::from(c.most) || self.mean() > f64::from(c.mean)
    }

    fn said(&self) -> String {
        format!("{} at most, {:.2} on average", self.most, self.mean())
    }

    fn json(&self) -> Value {
        json!({"painted": self.painted, "most": self.most, "mean": self.mean()})
    }
}

/// Both painters, the pictures each has read, and the browser one runs in.
struct Both {
    page: chrome::Page,
    given: BTreeSet<String>,
    pics: Pictures,
    dir: PathBuf,
}

impl Both {
    fn open(browser: &Path, work: &Path, dir: &Path, own: Vec<Option<Rgba>>) -> Result<Self> {
        let mut page = chrome::Page::launch(browser, work, 64, 64)?;
        let modules = [RESAMPLE, ART_DEPTH].map(|t| {
            t.lines()
                .map(|l| l.strip_prefix("export ").unwrap_or(l))
                .collect::<Vec<_>>()
                .join("\n")
        });
        // One script, so each file's own names are seen by the harness alone.
        page.eval(&format!(
            "(() => {{ {}\n{}\n{HARNESS}\nwindow.gpPainters = gpPainters; }})()",
            modules[0], modules[1]
        ))
        .context("reading the page's painter into the browser")?;
        Ok(Self {
            page,
            given: BTreeSet::new(),
            pics: Pictures::new(dir).with_own(own),
            dir: dir.to_owned(),
        })
    }

    /// Hands the page a picture the first time it is asked for.
    fn give(
        &mut self,
        kind: &str,
        n: u32,
        png: impl FnOnce() -> Result<Option<Vec<u8>>>,
    ) -> Result<()> {
        if self.given.insert(format!("{kind} {n}"))
            && let Some(png) = png()?
        {
            let b64 = base64::engine::general_purpose::STANDARD.encode(png);
            self.page
                .eval(&format!("gpPainters.picture('{kind}', {n}, '{b64}')"))?;
        }
        Ok(())
    }

    /// The theme's own file `n`, as the page loads it: the file's bytes.
    fn give_art(&mut self, art: &Art, n: u32) -> Result<()> {
        let Some(p) = art.files.get(n as usize).map(|f| self.dir.join(f)) else {
            return Ok(());
        };
        self.give("art", n, || {
            Ok(Some(
                std::fs::read(&p).with_context(|| p.display().to_string())?,
            ))
        })
    }

    fn give_for(&mut self, s: &Shown, d: &ArtDraw) -> Result<()> {
        match d.src {
            Src::Art(n) | Src::Part { art: n, .. } => self.give_art(&s.art, n)?,
            Src::Own(n) | Src::Tint(n, _) => self.give("own", n, || {
                Ok(s.own
                    .get(n as usize)
                    .and_then(Option::as_ref)
                    .map(Rgba::png))
            })?,
            Src::Stage(n) => {
                if let Some(st) = s.art.stage(n)
                    && self.given.insert(format!("stage {n}"))
                {
                    for p in gp_look::paint::stage_pieces(st) {
                        self.give_art(&s.art, p)?;
                    }
                    self.page
                        .eval(&format!("gpPainters.stage({n}, {})", page_stage(st)))?;
                }
            }
            Src::Letter { font, ch, size, .. } => {
                let ch_n = ch as u32;
                if let Some(f) = s.art.font(font)
                    && self.given.insert(format!("letter {font} {ch_n} {size}"))
                {
                    let l = f.letter(ch, size);
                    let mut b = Vec::with_capacity(8 + l.cover.len());
                    b.extend(l.w.to_le_bytes());
                    b.extend(l.h.to_le_bytes());
                    b.extend(&l.cover);
                    let b64 = base64::engine::general_purpose::STANDARD.encode(b);
                    self.page.eval(&format!(
                        "gpPainters.letter({font}, {ch_n}, {size}, '{b64}')"
                    ))?;
                }
            }
            Src::Fill(_) | Src::Backdrop => {}
        }
        Ok(())
    }

    /// `f` painted by the page's painter and by the tools', in that order.
    fn paint(&mut self, s: &Shown, f: &ArtFrame) -> Result<[Rgba; 2]> {
        for d in &f.draws {
            self.give_for(s, d)?;
        }
        let k = s.scale();
        let list: Vec<Value> = f.draws.iter().map(page_draw).collect();
        let ask = json!({
            "size": f.size, "scale": f.scale, "k": k, "clear": f.clear, "draws": list,
            "backdrop": f.backdrop.map(|(t, b, y0, y1)| json!([t, b, y0, y1])),
        });
        let got = self.page.eval(&format!("gpPainters.paint({ask})"))?;
        let png = base64::engine::general_purpose::STANDARD
            .decode(got.as_str().context("the browser gave no picture")?)?;
        let page = Rgba::from_png(&png).map_err(|e| anyhow!("the browser's picture: {e}"))?;
        let mut tools = Rgba::new(f.size[0] * k, f.size[1] * k);
        let [r, g, b] = f.clear;
        tools.pixels.fill([r, g, b, 255]);
        draws(
            &mut tools,
            [0, 0],
            i64::from(k),
            &f.draws,
            &s.art,
            f.backdrop,
            &mut self.pics,
        );
        Ok([page, tools])
    }

    fn apart(&mut self, s: &Shown, f: &ArtFrame) -> Result<Apart> {
        let [page, tools] = self.paint(s, f)?;
        Apart::of(&page, &tools, f.clear)
    }
}

/// A run to play: its name, its input and the level it starts in.
type Play = (String, InputLog, Option<String>);

/// The runs of the game in `dir`: `asked`, else every baseline it has, else
/// some frames with nothing held.
fn plays(dir: &Path, asked: &[String]) -> Result<Vec<Play>> {
    let own = dir.join("baselines");
    let mut files: Vec<PathBuf> = if asked.is_empty() {
        std::fs::read_dir(&own)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect()
    } else {
        asked
            .iter()
            .map(|b| {
                let named = own.join(format!("{b}.toml"));
                if named.is_file() { named } else { b.into() }
            })
            .collect()
    };
    files.sort();
    if files.is_empty() {
        let log = gp_evidence::input_log::generate(IDLE, &[])?;
        return Ok(vec![("nothing held".into(), log, None)]);
    }
    files
        .iter()
        .map(|f| {
            let (log, level) = gp_interp::baseline::read_input(f)
                .map_err(|e| anyhow!("reading a baseline: {e}"))?;
            let name = f.file_stem().unwrap_or_default().to_string_lossy();
            Ok((name.into_owned(), log, level))
        })
        .collect()
}

/// The frames painted of a run `long` frames long, counted from 1: `at`
/// where given, else `n` spread evenly, the last among them.
fn painted_frames(long: usize, n: u32, at: &[usize]) -> BTreeSet<usize> {
    if at.is_empty() {
        let n = n as usize;
        (1..=n)
            .map(|i| (long * i).div_ceil(n))
            .filter(|&f| f > 0)
            .collect()
    } else {
        at.iter()
            .copied()
            .filter(|f| (1..=long).contains(f))
            .collect()
    }
}

/// A picture painted alone that the two painters have apart.
struct Off {
    name: String,
    /// The run and its frame.
    at: String,
    /// Its place in game pixels: `[x, y, w, h]`.
    box_: [f64; 4],
    apart: Apart,
    /// Drawn with no transform at another size than its own.
    off_size: bool,
}

impl Off {
    fn json(&self) -> Value {
        let mut j = self.apart.json();
        j["picture"] = json!(self.name);
        j["frame"] = json!(self.at);
        j["box"] = json!(self.box_);
        j
    }
    fn said(&self) -> String {
        let [x, y, w, h] = self.box_;
        format!(
            "{}, {} ({w:.0} by {h:.0} at {x:.0},{y:.0}): {}{}",
            self.name,
            self.at,
            self.apart.said(),
            if self.off_size {
                "; it isn't made at its box times the scale (gp theme build --check names each such picture)"
            } else {
                ""
            }
        )
    }
}

/// The worst showing of each picture, the worst picture first.
fn worst(mut all: Vec<Off>) -> Vec<Off> {
    all.sort_by(|a, b| {
        (b.apart.most, b.apart.mean())
            .partial_cmp(&(a.apart.most, a.apart.mean()))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut seen = BTreeSet::new();
    all.retain(|o| seen.insert(o.name.clone()));
    all
}

pub(super) fn run(a: &PaintersArgs, paths: &Paths) -> Result<Outcome> {
    let look = gp_look::shown::look_dir(&a.dir).ok_or_else(|| {
        anyhow!(
            "{} is no large-art theme (it has no {LOOK_FILE}): only such a theme's pictures are painted by both painters",
            a.dir.display()
        )
    })?;
    let game = super::game_of(&a.game)?;
    let built = super::build(&game, a.rom.as_deref(), paths).map_err(|e| anyhow!("{e}"))?;
    if built.board.is_some() {
        bail!(
            "{} is drawn by its arcade board's art, and this check plays a theme over the game's own pictures only",
            game.title
        );
    }
    let assets = match (&built._lifted, &built.model.model.source) {
        (Some(t), _) => t.path().to_owned(),
        (None, Some(s)) => paths.home.join("work").join("assets").join(s),
        (None, None) => bail!("the model names no source, so it has no lifted assets to read"),
    };
    let bundle = gp_look::bundle(&built.model, &assets).map_err(|e| anyhow!("{e}"))?;
    let contract = std::fs::read_to_string(game.dir.join(gp_contract::CONTRACT_FILE))
        .ok()
        .map(|t| gp_contract::Contract::parse(&t))
        .transpose()
        .map_err(|e| anyhow!("{}: {e}", gp_contract::CONTRACT_FILE))?
        .map(|c| c.painters())
        .unwrap_or_default();
    let regions = gp_web_lift::regions(&game.dir).map_err(anyhow::Error::msg)?;
    let mut shown = Shown::open(&look, &built.art, &regions, a.scale)?;
    let plays = plays(&game.dir, &a.baseline)?;
    let browser = chrome::browser(a.browser.as_deref(), &paths.home)?;
    let work = tempfile::tempdir()?;
    let mut both = Both::open(&browser, work.path(), &look, shown.own.clone())?;

    // Each held picture alone, once for each way it is placed.
    let mut alone: BTreeMap<String, Apart> = BTreeMap::new();
    let (mut held, mut off, mut rest) = (0usize, Vec::new(), Vec::new());
    // The frames held, and those of them over the contract.
    let (mut whole_held, mut whole_off) = (0usize, Vec::new());
    let mut frames = Vec::new();
    let mut lines = Vec::new();
    for (name, log, level) in &plays {
        let at = match level {
            Some(l) => Bundle::new(
                &gp_interp::baseline::at_level(&built.model, l).map_err(anyhow::Error::msg)?,
                bundle.assets.clone(),
            ),
            None => bundle.clone(),
        };
        let mut rt = crate::theme_run::Run::open_with(&at, &game.dir, paths, a.module.as_deref())?;
        if !rt.not_run.is_empty() {
            bail!(
                "{}'s hooks {} run only in its game's module, and none was found: name it with --module (gp game build makes it)",
                game.title,
                rt.not_run.join(", ")
            );
        }
        shown.again();
        let input = gp_cli_kit::frames::frames(log);
        let wanted = painted_frames(input.len(), a.frames, &a.at);
        for (i, f) in input.iter().enumerate() {
            let (events, _) = rt.advance(f).map_err(anyhow::Error::msg)?;
            shown.step(rt.spec(), rt.world(), &events);
            if !wanted.contains(&(i + 1)) {
                continue;
            }
            let at = format!("frame {} of {name}", i + 1);
            let f = shown.frame(rt.spec(), rt.world());
            let whole = both.apart(&shown, &f)?;
            let whole_over = whole.over(&contract);
            for d in &f.draws {
                let is_held = shown.held(d);
                if !is_held && !whole_over {
                    continue;
                }
                let key = format!("{} {:?}", page_draw(d), f.backdrop);
                let m = match alone.get(&key) {
                    Some(m) => *m,
                    None => {
                        let one = ArtFrame {
                            clear: GREY,
                            draws: vec![d.clone()],
                            ..f.clone()
                        };
                        let m = both.apart(&shown, &one)?;
                        alone.insert(key, m);
                        held += usize::from(is_held);
                        m
                    }
                };
                if m.over(&contract) {
                    let o = Off {
                        name: shown.name(d),
                        at: at.clone(),
                        box_: [d.x, d.y, d.w, d.h].map(|v| v as f64 / ART_SUB as f64),
                        apart: m,
                        off_size: shown.off_size(d),
                    };
                    if is_held { &mut off } else { &mut rest }.push(o);
                }
            }
            let is_held = shown.held_whole(&f);
            whole_held += usize::from(is_held);
            lines.push(match (is_held, whole_over) {
                (true, true) => {
                    whole_off.push(format!("{at}: {}", whole.said()));
                    format!("APART {at}: {}", whole.said())
                }
                (false, _) => format!("{at}: {}, not held", whole.said()),
                (true, false) => format!("{at}: {}", whole.said()),
            });
            let mut j = whole.json();
            j["run"] = json!(name);
            j["frame"] = json!(i + 1);
            j["held"] = json!(is_held);
            frames.push(j);
        }
    }
    let missing = both.pics.missing(&shown.art);
    both.page.close();
    if frames.is_empty() {
        bail!("no frame was painted: --at names none a run has");
    }
    let (off, rest) = (worst(off), worst(rest));
    let ok = off.is_empty() && whole_off.is_empty() && missing.is_empty();
    for f in &missing {
        lines.push(format!("MISSING {f}: the theme's file couldn't be read"));
    }
    for o in &off {
        lines.push(format!("APART {}", o.said()));
    }
    for o in &rest {
        lines.push(format!("apart, not held: {}", o.said()));
    }
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let allowed = format!("{} at most and {} on average", contract.most, contract.mean);
    lines.push(if !off.is_empty() {
        format!(
            "FAIL: the two painters have {} further apart than the contract's {allowed}: {}",
            count(off.len(), "picture"),
            off.iter().map(Off::said).next().unwrap_or_default()
        )
    } else if let Some(first) = whole_off.first() {
        format!(
            "FAIL: the two painters have {} further apart than the contract's {allowed}: {first}",
            count(whole_off.len(), "frame"),
        )
    } else if !missing.is_empty() {
        format!("FAIL: {} couldn't be read", missing.join(", "))
    } else if held == 0 && whole_held == 0 {
        format!(
            "PASS: nothing to hold in {}: no picture of the theme is drawn there at its own size, scaled, turned or by lines",
            count(frames.len(), "frame")
        )
    } else {
        format!(
            "PASS: {} of {} whole, and {} of the theme's pictures in them, at their own size, scaled, turned or drawn by lines, are within the contract's {allowed} in both painters",
            whole_held,
            count(frames.len(), "frame"),
            count(held, "showing"),
        )
    });
    Ok(Outcome {
        json: json!({
            "ok": ok, "theme": look, "game": game.dir, "scale": shown.scale(),
            "allowed": {"most": contract.most, "mean": contract.mean},
            "held": held, "frames_held": whole_held, "frames": frames, "missing": missing,
            "apart": off.iter().map(Off::json).collect::<Vec<_>>(),
            "not_held": rest.iter().map(Off::json).collect::<Vec<_>>(),
        }),
        text: lines.join("\n"),
        exit: u8::from(!ok),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Glide, a scratch game whose view is a camera that turns, with a theme
    /// made up here: a field and clouds on planes, hills at the horizon and a
    /// post with a picture a side, each in soft shades.
    struct Rig {
        _d: tempfile::TempDir,
        paths: Paths,
        game: PathBuf,
        theme: PathBuf,
        assets: PathBuf,
    }

    fn rig() -> Rig {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/glide");
        let d = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(&d.path().join("home"));
        let game = d.path().join("glide");
        std::fs::create_dir_all(game.join("baselines")).unwrap();
        for f in [
            "model.toml",
            "template.toml",
            "authored.toml",
            "asset-map.toml",
            "tiles.pix",
            "fidelity.toml",
            "baselines/main.toml",
        ] {
            std::fs::copy(from.join(f), game.join(f)).unwrap();
        }
        // Its pictures as gp template build lifts them: no ROM.
        let assets = paths.home.join("work/assets/glide");
        std::fs::create_dir_all(&assets).unwrap();
        let b = gp_assets::authored::Authored::load(&game)
            .unwrap()
            .build()
            .unwrap();
        let map = gp_assets::AssetMap::parse(&b.map_text).unwrap();
        for f in gp_assets::lift(&b.image, &map, &b.map_text).unwrap().0 {
            std::fs::write(assets.join(&f.name), &f.bytes).unwrap();
        }
        let theme = game.join("themes/flight/theme");
        std::fs::create_dir_all(theme.join("art")).unwrap();
        std::fs::write(
            theme.join(LOOK_FILE),
            "gp-look 1\nid flight\ntitle Flight\nart art.txt\n",
        )
        .unwrap();
        std::fs::copy(from.join("flight.txt"), theme.join("art.txt")).unwrap();
        for (i, (name, w, h)) in [
            ("front", 96, 192),
            ("corner", 96, 192),
            ("side", 96, 192),
            ("far-corner", 96, 192),
            ("back", 96, 192),
            ("clouds", 256, 256),
            ("field", 256, 256),
            ("hills", 1024, 160),
        ]
        .into_iter()
        .enumerate()
        {
            let mut p = Rgba::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    // Up and down again, so the picture meets itself where
                    // it is repeated.
                    let v = |n: u32| (n % 64).min(64 - n % 64) as u8 * 2;
                    // The clouds are thin here and thick there (GitHub issue
                    // 401).
                    let a = if name == "clouds" {
                        40 + v(x + 2 * y) + v(3 * x + 40) / 2
                    } else {
                        255
                    };
                    p.set(x, y, [v(x), v(y), 25 * i as u8, a]);
                }
            }
            std::fs::write(theme.join(format!("art/{name}.png")), p.png()).unwrap();
        }
        Rig {
            _d: d,
            paths,
            game,
            theme,
            assets,
        }
    }

    /// The draws are the page's own, word for word, and the tools' picture
    /// of them is the one gp_look::shown paints, on every frame of a run.
    #[test]
    fn a_frame_is_the_pages_and_the_tools_own() {
        let r = rig();
        let model = gp_model::parts::read(&r.game).unwrap();
        let bundle = gp_look::bundle(&model, &r.assets).unwrap();
        let mut rt = crate::theme_run::Run::open_with(&bundle, &r.game, &r.paths, None).unwrap();
        let art = gp_look::present::art(&model, rt.spec(), &r.assets).unwrap();
        let mut page = gp_web::Preview::load(&bundle.to_bytes()).unwrap();
        page.load_present(&gp_present::text::write(&art.present))
            .unwrap();
        page.load_art(&std::fs::read_to_string(r.theme.join("art.txt")).unwrap())
            .unwrap();
        let mut tools = gp_look::shown::LookShown::open(&r.theme, &art, &[], 4096).unwrap();
        let mut shown = Shown::open(&r.theme, &art, &[], None).unwrap();
        let mut pics = Pictures::new(&r.theme).with_own(shown.own.clone());
        let (log, _) =
            gp_interp::baseline::read_input(&r.game.join("baselines/main.toml")).unwrap();
        let mut held = 0;
        let mut any = None;
        let mut last = None;
        for (i, f) in gp_cli_kit::frames::frames(&log)
            .iter()
            .enumerate()
            .take(120)
        {
            let (events, _) = rt.advance(f).unwrap();
            shown.step(rt.spec(), rt.world(), &events);
            tools.step(rt.spec(), rt.world(), &events);
            page.step_input(f).unwrap();
            let ours = shown.frame(rt.spec(), rt.world());
            let theirs: Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
            let list: Vec<Value> = ours.draws.iter().map(page_draw).collect();
            assert_eq!(json!(list), theirs["draws"], "frame {i}");
            held += ours.draws.iter().filter(|d| shown.held(d)).count();
            any = ours.draws.first().cloned();
            if i % 40 == 39 {
                let k = shown.scale();
                let mut img = Rgba::new(ours.size[0] * k, ours.size[1] * k);
                let [r, g, b] = ours.clear;
                img.pixels.fill([r, g, b, 255]);
                draws(
                    &mut img,
                    [0, 0],
                    i64::from(k),
                    &ours.draws,
                    &shown.art,
                    ours.backdrop,
                    &mut pics,
                );
                assert!(img == tools.frame(rt.spec(), rt.world()), "frame {i}");
            }
            last = Some(ours);
        }
        assert!(held > 120, "{held}");
        // A picture drawn with no transform is held where it is made at its
        // box times the scale (front.png is 96 by 192, the scale 4), and
        // one that isn't is the theme's to make so (GitHub issue 404).
        let front = shown.art.files.iter().position(|f| f == "art/front.png");
        let plain = |w: i64| ArtDraw {
            src: Src::Art(front.unwrap() as u32),
            w: w * ART_SUB,
            h: 48 * ART_SUB,
            transform: None,
            slants: Vec::new(),
            ..any.clone().unwrap()
        };
        assert!(shown.held(&plain(24)) && !shown.off_size(&plain(24)));
        assert!(!shown.held(&plain(25)) && shown.off_size(&plain(25)));
        // And a whole frame is held but for one with such a picture.
        let mut whole = last.unwrap();
        assert!(shown.held_whole(&whole));
        whole.draws.push(plain(25));
        assert!(!shown.held_whole(&whole));
    }

    #[test]
    fn the_frames_painted_are_spread_and_end_with_the_last() {
        let all =
            |long, n, at: &[usize]| painted_frames(long, n, at).into_iter().collect::<Vec<_>>();
        assert_eq!(all(300, 3, &[]), [100, 200, 300]);
        assert_eq!(all(2, 6, &[]), [1, 2]);
        assert_eq!(all(0, 6, &[]), [0usize; 0]);
        assert_eq!(all(300, 6, &[301, 7, 0]), [7]);
    }

    #[test]
    fn two_pictures_are_apart_by_their_worst_colour_where_either_painted() {
        let mut a = Rgba::new(2, 2);
        a.pixels.fill([90, 90, 90, 255]);
        let mut b = a.clone();
        a.set(0, 0, [100, 90, 60, 255]);
        b.set(0, 0, [104, 90, 40, 255]);
        b.set(1, 0, [90, 91, 90, 255]);
        let m = Apart::of(&a, &b, GREY).unwrap();
        assert_eq!((m.painted, m.most, m.sum), (2, 20, 21));
        let c = |most, mean| gp_contract::Painters {
            most,
            mean,
            ..Default::default()
        };
        assert!(m.over(&c(16, 16)) && m.over(&c(20, 10)) && !m.over(&c(20, 11)));
        assert!(Apart::of(&a, &Rgba::new(1, 2), GREY).is_err());
    }

    /// The whole command in a real browser, where one is here
    /// (`GP_CHROME`, else the person's home's): the theme's frames and
    /// pictures are within its contract, and with a contract that allows
    /// nothing the frame and the pictures apart are named, each with how
    /// far.
    #[test]
    fn a_games_own_theme_is_painted_by_both_painters() {
        let home = std::env::var_os("HOME").map(|h| Path::new(&h).join(".gameprinter"));
        let browser = std::env::var_os("GP_CHROME")
            .map(PathBuf::from)
            .or_else(|| chrome::installed(&home?));
        let Some(browser) = browser else {
            eprintln!("skipped: no Chrome Headless Shell (gp theme look play downloads it)");
            return;
        };
        let r = rig();
        let ask = |frames| PaintersArgs {
            dir: r.game.join("themes/flight"),
            game: r.game.clone(),
            baseline: Vec::new(),
            frames,
            at: Vec::new(),
            scale: None,
            module: None,
            rom: None,
            browser: Some(browser.clone()),
        };
        let o = run(&ask(3), &r.paths).unwrap();
        println!("{}", o.text);
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["frames"].as_array().unwrap().len(), 3);
        // Every frame is held whole: its last has a post three times its
        // size over the sky, whose top edge was 22 of 255 apart (GitHub
        // issue 405).
        assert_eq!(o.json["frames_held"], 3, "{}", o.text);
        assert!(o.json["held"].as_u64().unwrap() > 6, "{}", o.text);

        let contract = r.game.join("fidelity.toml");
        let was = std::fs::read_to_string(&contract).unwrap();
        std::fs::write(
            &contract,
            format!("{was}\n[painters]\nmost = 0\nmean = 0\n"),
        )
        .unwrap();
        let o = run(&ask(1), &r.paths).unwrap();
        println!("{}", o.text);
        assert_eq!(o.exit, 1, "{}", o.text);
        let apart = o.json["apart"].as_array().unwrap();
        assert!(!apart.is_empty(), "{}", o.text);
        assert!(apart[0]["most"].as_u64().unwrap() > 0);
        assert!(apart[0]["picture"].as_str().unwrap().starts_with("art/"));
        assert!(o.text.contains("APART art/"), "{}", o.text);
        assert!(o.text.contains("APART frame 600 of main"), "{}", o.text);

        // A folder that is no large-art theme is refused in words.
        let mut none = ask(1);
        none.dir = r.game.join("baselines");
        let e = run(&none, &r.paths).err().unwrap().to_string();
        assert!(e.contains("no large-art theme"), "{e}");
    }
}
