//! The screen measure's pictures for a lockstep of the original in gp-nes
//! and the model (gp_interp::screen). The original's picture is the
//! emulator's frame and the pixels its sprites cover; the model's is its
//! presentation drawn on the CPU (gp_present::raster), on the host, from a
//! world decoded from the module's canonical state and the pictures
//! gp-look draws. The tool's own drawing code decides the score.
//!
//! Decoding the pictures is the expensive part, so the last model's are
//! kept, by the assets folder and the model's text.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Result;

use gp_interp::lockstep::Screens;
use gp_interp::screen::Options;
use gp_nes::protocol::NesRuntime;
use gp_present::raster::{self, Frame, Image};
use gp_present::{Animator, Present};

use crate::hosted::Model;

/// A model's presentation with its pictures decoded.
pub struct Art {
    pub present: Present,
    pub pics: Vec<Option<Image>>,
    /// Each HUD field's name: "the score".
    pub fields: Vec<String>,
    /// On an arcade board, where its bodies go on the original's screen.
    board: Option<Board>,
    /// On an arcade board, the model's own board art (its levels'
    /// `present.board` and its entities' `board_sprite`), drawn by the
    /// board's own drawing; None when it names none.
    board_art: Option<gp_look::board::BoardArt>,
}

impl Art {
    /// Whether the bodies go on an arcade board's screen.
    pub fn on_board(&self) -> bool {
        self.board.is_some()
    }
}

/// An arcade model's bodies placed on its board's screen. In a model whose
/// state mapping says `board_units` (feature `platform.board_units`) the
/// positions are the board's own units, top left with y down, and the
/// whole scene but its HUD is only multiplied by the unit
/// ([`gp_arcade::video::UNIT`] screen pixels). Otherwise they are the
/// game's object slots' bytes, as the state mapping reads them (sprite
/// RAM's bytes; docs/formats/tracks.md, docs/capture-presentation.md), and
/// the board draws a sprite with those bytes at
/// `gp_arcade::video::sprite_place`: a body goes where the board would draw
/// a sprite with its position as its bytes, its picture scaled by the
/// unit. The NES has none of this: its model's units are the screen's
/// pixels.
struct Board {
    /// Each picture's copy scaled by the unit, as an index into
    /// `Art::pics`, by the picture's own index (None for a picture not
    /// scaled: in the bytes, one no body frame draws).
    scaled: Vec<Option<u32>>,
    /// The positions are the board's own units.
    board_units: bool,
}

impl Board {
    /// The board's placement for an arcade lift (`assets` holding one),
    /// with each body frame's picture in `pics` scaled by the unit (every
    /// picture, in the board's units), its copy put at the end of `pics`;
    /// None for an NES lift.
    fn of(
        assets: &Path,
        present: &Present,
        pics: &mut Vec<Option<Image>>,
        board_units: bool,
    ) -> Option<Self> {
        let map = std::fs::read_to_string(assets.join(gp_interp::lifted::MAP_FILE)).ok()?;
        if !gp_assets::arcade::is_arcade(&map) {
            return None;
        }
        let unit = gp_arcade::video::UNIT as u32;
        let mut scaled = vec![None; pics.len()];
        let each: Vec<u32> = if board_units {
            (0..pics.len() as u32).collect()
        } else {
            present.frames.iter().flatten().copied().collect()
        };
        for pic in each {
            let i = pic as usize;
            let Some(Some(img)) = pics.get(i) else {
                continue;
            };
            if scaled[i].is_some() {
                continue;
            }
            let (w, h) = (img.w * unit, img.h * unit);
            let px = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x / unit, y / unit)))
                .map(|(x, y)| img.px[(y * img.w + x) as usize])
                .collect();
            scaled[i] = Some(pics.len() as u32);
            pics.push(Some(Image { w, h, px }));
        }
        Some(Self {
            scaled,
            board_units,
        })
    }

    /// A picture's scaled copy, or the picture.
    fn pic(&self, pic: u32) -> u32 {
        self.scaled
            .get(pic as usize)
            .copied()
            .flatten()
            .unwrap_or(pic)
    }

    /// The scene's bodies moved onto the board's screen: each where the
    /// board draws a sprite with its body's position as its bytes (a draw
    /// with no body, a copy or an effect, by its own place), keeping the
    /// picture's offset from the position, all scaled by the unit, with
    /// the picture's scaled copy. The board doesn't scroll, so the camera
    /// doesn't move them. In the board's units a body is where it is, and
    /// the level, its tints and its changed cells are scaled too.
    fn place(&self, scene: &mut gp_present::Scene, w: &gp_sim::World) {
        use gp_arcade::video::{UNIT, sprite_place};
        let unit = i64::from(UNIT);
        let [cx, cy] = scene.camera;
        if self.board_units {
            scene.level = scene.level.map(|l| self.pic(l));
            for (m, _) in &mut scene.tints {
                *m = self.pic(*m);
            }
            for c in &mut scene.cells {
                c.x = (c.x - cx) * unit + cx;
                c.y = (c.y - cy) * unit + cy;
                c.pic = self.pic(c.pic);
            }
        }
        for (i, d) in scene.bodies.iter_mut().enumerate() {
            let Some(d) = d else { continue };
            let (bx, by) = w
                .bodies
                .get(i)
                .map_or((d.x, d.y), |b| (b.x.floor(), b.y.floor()));
            let (px, py) = if self.board_units {
                (bx as i32, by as i32)
            } else {
                sprite_place(bx as i32, by as i32)
            };
            d.x = (i64::from(px) + d.x - bx) * unit + cx;
            d.y = (i64::from(py) + d.y - by) * unit + cy;
            if let Some(Some(p)) = self.scaled.get(d.pic as usize) {
                d.pic = *p;
            }
        }
        for c in scene.cut.iter_mut().flatten() {
            *c = c.map(|v| v * unit);
        }
        for (k, dx, dy) in scene.split.iter_mut().flatten() {
            *k = k.map(|v| v * unit);
            *dx *= unit;
            *dy *= unit;
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Art {
    /// Art with no pictures, for tests that draw their own frames.
    pub fn empty() -> Self {
        Art {
            present: Present::default(),
            pics: Vec::new(),
            fields: Vec::new(),
            board: None,
            board_art: None,
        }
    }
}

/// The last model's pictures, by the assets folder and the model's text.
static ART: Mutex<Option<(String, Arc<Art>)>> = Mutex::new(None);

fn decode(png: &[u8]) -> Result<Image> {
    let mut d = png::Decoder::new(std::io::Cursor::new(png));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info()?;
    let mut buf = vec![
        0;
        r.output_buffer_size()
            .ok_or_else(|| anyhow::anyhow!("a picture too big to decode"))?
    ];
    let info = r.next_frame(&mut buf)?;
    let n = info.color_type.samples();
    let px = buf[..info.buffer_size()]
        .chunks(n)
        .map(|c| match n {
            1 => [c[0], c[0], c[0], 255],
            2 => [c[0], c[0], c[0], c[1]],
            3 => [c[0], c[1], c[2], 255],
            _ => [c[0], c[1], c[2], c[3]],
        })
        .collect();
    Ok(Image {
        w: info.width,
        h: info.height,
        px,
    })
}

/// The model's art from its lifted assets in `assets`, decoded once.
/// `board_units` is its state mapping's ([`gp_interp::mapping::Mapping::board_units`]):
/// an arcade model's positions are the board's own units.
pub fn art(
    model: &gp_model::Model,
    spec: &gp_sim::Spec,
    assets: &Path,
    board_units: bool,
) -> Result<Arc<Art>> {
    let key = format!(
        "{}\n{}\n{board_units}",
        assets.display(),
        gp_evidence::Hash::of(model.to_toml().as_bytes())
    );
    let lock = || ART.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, a)) = lock().as_ref()
        && *k == key
    {
        return Ok(a.clone());
    }
    let art = gp_look::present::art(model, spec, assets).map_err(anyhow::Error::msg)?;
    let by_file: BTreeMap<&str, &[u8]> = art
        .pictures
        .iter()
        .map(|p| (p.file.as_str(), p.png.as_slice()))
        .collect();
    let mut pics = art
        .present
        .pictures
        .iter()
        .map(|p| by_file.get(p.file.as_str()).map(|b| decode(b)).transpose())
        .collect::<Result<Vec<_>>>()?;
    let board = Board::of(assets, &art.present, &mut pics, board_units);
    let board_art = match &board {
        Some(_) => gp_look::board::BoardArt::load(model, spec, assets)
            .map_err(anyhow::Error::msg)?
            .map(|a| a.in_board_units(board_units)),
        None => None,
    };
    let fields = art
        .present
        .hud
        .as_ref()
        .map(|h| {
            h.fields
                .iter()
                .map(|f| match &f.source {
                    gp_present::Source::Counter(i) => spec
                        .counters
                        .get(*i)
                        .map_or_else(String::new, |c| format!("the {}", c.name)),
                    gp_present::Source::Level => "the level's name".to_owned(),
                    gp_present::Source::Text(t) => format!("\"{}\"", t.trim()),
                })
                .collect()
        })
        .unwrap_or_default();
    let a = Arc::new(Art {
        present: art.present,
        pics,
        fields,
        board,
        board_art,
    });
    *lock() = Some((key, a.clone()));
    Ok(a)
}

/// The original's frame: the emulator's picture, in the palette the
/// generator draws the model's pictures with (`nes_colors`), so the same
/// NES color is the same RGB on both sides; and its sprites' pixels.
pub fn original_frame(o: &NesRuntime) -> Frame {
    use gp_nes::video::{HEIGHT, WIDTH};
    let colors = nes_palette();
    Frame {
        w: WIDTH as u32,
        h: HEIGHT as u32,
        rgb: o
            .nes()
            .frame_colors()
            .iter()
            .map(|c| colors[usize::from(*c)])
            .collect(),
        sprite: o.nes().sprite_mask(),
        visible: [0, 0, WIDTH as u32, HEIGHT as u32],
        things: Vec::new(),
    }
}

/// The NES colours by index, as the generator draws the model's pictures.
pub fn nes_palette() -> &'static [[u8; 3]; 64] {
    static COLORS: std::sync::OnceLock<[[u8; 3]; 64]> = std::sync::OnceLock::new();
    COLORS.get_or_init(gp_look::present::nes_colors)
}

/// An original that shows a picture: the emulator, or its side of a clip
/// played back from a tape (`crate::tape`).
pub trait Shows: gp_runtime::Runtime {
    /// The picture it shows now.
    fn shown(&self) -> Frame;
    /// Draws the frames it steps from now on.
    fn draw(&mut self);
}

impl Shows for NesRuntime {
    fn shown(&self) -> Frame {
        original_frame(self)
    }

    fn draw(&mut self) {
        self.set_video(true);
    }
}

impl Shows for crate::original::OriginalRuntime {
    fn shown(&self) -> Frame {
        match self {
            Self::Nes(n) => original_frame(n),
            Self::Arcade(a) => arcade_frame(a.mcr()),
        }
    }

    fn draw(&mut self) {
        self.set_video(true);
    }
}

/// An arcade original's frame: its picture, from its pens and the
/// palette they were drawn with.
pub fn arcade_frame(t: &dyn gp_arcade::Board) -> Frame {
    if t.gfx().is_none() {
        // A board whose pens aren't the MCR's: its picture as it shows
        // it, and its own sprite mask.
        let (w, h, _) = t.spec().screen;
        let rgb = t
            .picture()
            .iter()
            .map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])
            .collect();
        return picture_frame(w, h, rgb, t.sprite_mask());
    }
    let (pens, palette) = t.pens();
    let rgb: Vec<[u8; 3]> = palette
        .iter()
        .map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])
        .collect();
    arcade_pens_frame(pens, &rgb)
}

/// A frame from an arcade board's pens (0 to 63, a pixel, with
/// gp_arcade::video::SPRITE_BIT where a sprite drew it) and its 64
/// colours. The sprite bits are the frame's sprite mask, as gp-nes's
/// sprite_mask is the NES frame's: every pixel a sprite drew.
pub fn arcade_pens_frame(pens: &[u8], palette: &[[u8; 3]]) -> Frame {
    use gp_arcade::video::{HEIGHT, SPRITE_BIT, WIDTH};
    Frame::indexed(WIDTH as u32, HEIGHT as u32, pens, palette, SPRITE_BIT)
}

/// A frame from a picture's colours and which of its pixels a sprite
/// drew.
pub fn picture_frame(w: u32, h: u32, rgb: Vec<[u8; 3]>, sprite: Vec<bool>) -> Frame {
    Frame {
        w,
        h,
        rgb,
        sprite,
        visible: [0, 0, w, h],
        things: Vec::new(),
    }
}

/// [`arcade_frame`] as bytes a tape keeps, for a board whose pens aren't
/// the MCR's: the width and height (two bytes each, low first), then a
/// pixel's red, green, blue and whether a sprite drew it.
pub fn arcade_frame_bytes(t: &dyn gp_arcade::Board) -> Vec<u8> {
    let f = arcade_frame(t);
    let mut out = Vec::with_capacity(4 + f.rgb.len() * 4);
    out.extend((f.w as u16).to_le_bytes());
    out.extend((f.h as u16).to_le_bytes());
    for (c, s) in f.rgb.iter().zip(&f.sprite) {
        out.extend([c[0], c[1], c[2], u8::from(*s)]);
    }
    out
}

/// The frame [`arcade_frame_bytes`] kept, or None for other bytes.
pub fn arcade_frame_of_bytes(bytes: &[u8]) -> Option<Frame> {
    let (head, px) = bytes.split_at_checked(4)?;
    let w = u32::from(u16::from_le_bytes([head[0], head[1]]));
    let h = u32::from(u16::from_le_bytes([head[2], head[3]]));
    let (px, rest) = px.as_chunks::<4>();
    if !rest.is_empty() || px.len() != (w * h) as usize || px.is_empty() {
        return None;
    }
    Some(picture_frame(
        w,
        h,
        px.iter().map(|p| [p[0], p[1], p[2]]).collect(),
        px.iter().map(|p| p[3] != 0).collect(),
    ))
}

/// A black frame of this size, for a picture a tape lacks.
pub fn blank_frame(w: usize, h: usize) -> Frame {
    Frame {
        w: w as u32,
        h: h as u32,
        rgb: vec![[0; 3]; w * h],
        sprite: vec![false; w * h],
        visible: [0, 0, w as u32, h as u32],
        things: Vec::new(),
    }
}

/// The scene of a world and its spec as a runtime draws it by default:
/// with the console's sprite limit when the model has one
/// (`gp_present::view::limit`), so the sprites the original drops on a
/// crowded line are dropped here too.
fn world_scene(
    art: &Art,
    anim: &Animator,
    spec: &gp_sim::Spec,
    w: &gp_sim::World,
) -> gp_present::Scene {
    use gp_present::view;
    let mut scene = anim.scene(&art.present, spec, w);
    if art.present.screen.sprite_limit.is_some() {
        let (level_w, wall) = view::level_edges(spec, w);
        let win = view::window(&art.present.screen, scene.camera, None, level_w, wall);
        view::limit(&art.present, &mut scene, &win, w.frame);
    }
    scene
}

/// The model's frame: its scene drawn with its pictures, on an arcade
/// board placed as the board draws its sprites ([`Board`]). A level with
/// board art is the board's own picture ([`board_frame`]).
pub fn model_frame(art: &Art, anim: &Animator, m: &Model) -> Frame {
    world_frame(art, anim, m.spec(), m.world())
}

/// [`model_frame`] of a model played frame by frame: on a level with board
/// art its sprites are a frame late, as the board's are
/// ([`gp_look::board::SpriteLag`], kept in `lag`).
pub fn model_frame_lagged(
    art: &Art,
    anim: &Animator,
    m: &Model,
    lag: &mut gp_look::board::SpriteLag,
) -> Frame {
    let w = art.lagged(m.world(), lag);
    world_frame(art, anim, m.spec(), w.as_ref().unwrap_or(m.world()))
}

/// [`model_frame`] of a world and its spec, for a caller with no runtime
/// (`gp level render --art`).
pub fn world_frame(art: &Art, anim: &Animator, spec: &gp_sim::Spec, w: &gp_sim::World) -> Frame {
    let mut scene = world_scene(art, anim, spec, w);
    if let Some(b) = &art.board {
        b.place(&mut scene, w);
    }
    let names: Vec<String> = w
        .bodies
        .iter()
        .map(|b| {
            spec.kinds
                .get(b.kind)
                .map(|k| k.name.clone())
                .unwrap_or_default()
        })
        .collect();
    if let Some(ba) = &art.board_art
        && let Some(f) = board_frame(art, ba, w, &scene, &names)
    {
        return f;
    }
    raster::draw(&art.present, w, &art.pics, &scene, &names, &art.fields)
}

impl Art {
    /// The world the board draws `w`'s frame from, its bodies the frame
    /// before's ([`gp_look::board::SpriteLag`]); None to draw `w` itself
    /// (no board art, or no frame before in `lag`).
    pub fn lagged(
        &self,
        w: &gp_sim::World,
        lag: &mut gp_look::board::SpriteLag,
    ) -> Option<gp_sim::World> {
        let ba = self.board_art.as_ref()?;
        lag.lagged(ba, w, &[]).map(|(w, _)| w)
    }

    /// The boxes of the bodies' other board sprites (`board_sprite.extra`)
    /// on a frame of the world, each with its body's index, in the board
    /// picture's pixels; none off a level with board art.
    pub fn extra_sprites(
        &self,
        w: &gp_sim::World,
        scene: &gp_present::Scene,
    ) -> Vec<(usize, [i64; 4])> {
        let Some(ba) = &self.board_art else {
            return Vec::new();
        };
        let shown: Vec<bool> = (0..w.bodies.len())
            .map(|i| scene.bodies.get(i).is_some_and(Option::is_some))
            .collect();
        ba.layout(w, &shown, &scene.rank)
            .map(|pic| {
                pic.drawn
                    .iter()
                    .filter(|d| d.extra.is_some())
                    .map(|d| (d.body, d.rect))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The board's sprite entries on a frame of the world, as its picture
    /// draws them: each one's picture code (0 to 511) and box in the board
    /// picture's pixels. None off a level with board art.
    pub fn board_sprites(
        &self,
        w: &gp_sim::World,
        scene: &gp_present::Scene,
    ) -> Option<Vec<(u16, [i64; 4])>> {
        let ba = self.board_art.as_ref()?;
        let shown: Vec<bool> = (0..w.bodies.len())
            .map(|i| scene.bodies.get(i).is_some_and(Option::is_some))
            .collect();
        ba.layout(w, &shown, &scene.rank)
            .map(|pic| pic.drawn.iter().map(|d| (d.code, d.rect)).collect())
    }

    /// Whether its bodies are placed on an arcade board's screen in the
    /// board's own units (a mapping's `board_units`): screen pixels are
    /// then [`gp_arcade::video::UNIT`] to one of the model's.
    pub fn in_board_units(&self) -> bool {
        self.board.as_ref().is_some_and(|b| b.board_units)
    }
}

/// An arcade model's frame on a level with board art: the board's own
/// picture of the stage and of the bodies that are its sprites
/// (gp_look::board), and over it the other bodies drawn by tile kind as
/// before, placed as the board places them. None when the world's level
/// has no board art.
fn board_frame(
    art: &Art,
    ba: &gp_look::board::BoardArt,
    w: &gp_sim::World,
    scene: &gp_present::Scene,
    names: &[String],
) -> Option<Frame> {
    let shown: Vec<bool> = (0..w.bodies.len())
        .map(|i| scene.bodies.get(i).is_some_and(Option::is_some))
        .collect();
    let pic = ba.draw(w, &shown, &scene.rank)?;
    let rgb: Vec<[u8; 3]> = pic
        .palette
        .iter()
        .map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])
        .collect();
    let mut f = arcade_pens_frame(&pic.pens, &rgb);
    // The bodies the board doesn't draw, by tile kind, over its picture.
    let mut rest = scene.clone();
    for (i, d) in rest.bodies.iter_mut().enumerate() {
        if w.bodies.get(i).is_some_and(|b| ba.draws_kind(b.kind)) {
            *d = None;
        }
    }
    let r = raster::draw(&art.present, w, &art.pics, &rest, names, &art.fields);
    if (r.w, r.h) == (f.w, f.h) {
        for (i, on) in r.sprite.iter().enumerate() {
            if *on {
                f.rgb[i] = r.rgb[i];
                f.sprite[i] = true;
            }
        }
    }
    f.things = r.things;
    f.things.extend(pic.drawn.iter().map(|d| raster::Thing {
        name: names.get(d.body).cloned().unwrap_or_default(),
        rect: d.rect,
        sprite: true,
    }));
    Some(f)
}

/// Called with each compared frame's two pictures, the original's and the
/// model's, in the lockstep's frame order (`None` where there is nothing
/// to compare yet): the mechanic page's review keeps them.
pub type Keep = Box<dyn FnMut(Option<(&Frame, &Frame)>)>;

/// The two pictures for a lockstep: the model's animation steps with it.
pub struct Probe {
    /// Given each frame's pictures as they're compared.
    pub keep: Option<Keep>,
    art: Arc<Art>,
    anim: Animator,
    opts: Options,
    /// The model's last pictures, newest last, for the original's lag.
    back: std::collections::VecDeque<Frame>,
    /// The board's one-frame sprite lag over the model's frames.
    sprite_lag: gp_look::board::SpriteLag,
    /// The original's frame from which its pictures are drawn: the frame
    /// before the first compared one. Before it the emulator runs without
    /// drawing, which is faster.
    pub video_from: u64,
}

/// Starts each body's animation where the original's is, from a
/// mapping's `present.<kind>[i].frame` and `.timer` values: the `i`th
/// body of that kind gets them ([`Animator::seed`]).
pub fn seed(
    anim: &mut Animator,
    present: &Present,
    spec: &gp_sim::Spec,
    w: &gp_sim::World,
    values: &[(String, i64)],
) {
    let mut by_body: std::collections::BTreeMap<usize, (Option<u32>, Option<u32>)> =
        std::collections::BTreeMap::new();
    for (path, v) in values {
        let Ok(p) = gp_model::Path::parse(path) else {
            continue;
        };
        let (Some(kind), Some(gp_model::path::Index::At(k)), Some(part)) = (
            p.segments.get(1).map(|s| s.name.as_str()),
            p.segments.get(1).and_then(|s| s.index.clone()),
            p.segments.get(2).map(|s| s.name.as_str()),
        ) else {
            continue;
        };
        let Some(ki) = spec.kinds.iter().position(|x| x.name == kind) else {
            continue;
        };
        let Some(body) = usize::try_from(k).ok().and_then(|k| {
            w.bodies
                .iter()
                .enumerate()
                .filter(|(_, b)| b.kind == ki)
                .nth(k)
                .map(|(i, _)| i)
        }) else {
            continue;
        };
        let v = u32::try_from((*v).max(0)).unwrap_or(u32::MAX);
        let e = by_body.entry(body).or_default();
        match part {
            "frame" => e.0 = Some(v),
            "timer" => e.1 = Some(v),
            _ => {}
        }
    }
    for (body, (frame, timer)) in by_body {
        anim.seed(present, w, body, frame, timer);
    }
}

/// The screen measure's options for the NES: exact colors, no pixels
/// allowed, and the picture one frame behind the RAM.
pub fn nes_options() -> Options {
    Options {
        lag: 1,
        ..Options::default()
    }
}

/// The screen measure's options for a platform. An arcade board's picture
/// is drawn as its VBLANK starts, where its frame ends, from the RAM as it
/// stands then, so it isn't behind the RAM: no lag. (Its sprites are a
/// frame late, the program's own copy into sprite RAM; the model's are
/// drawn so too, [`Probe`]'s sprite lag.) Exact colors, no pixels allowed,
/// as for the NES.
pub fn options_for(platform: crate::original::Platform) -> Options {
    match platform {
        crate::original::Platform::Nes => nes_options(),
        crate::original::Platform::Arcade => Options::default(),
    }
}

impl Probe {
    pub fn new(art: Arc<Art>, opts: Options) -> Self {
        Self {
            keep: None,
            art,
            anim: Animator::new(),
            opts,
            back: std::collections::VecDeque::new(),
            sprite_lag: gp_look::board::SpriteLag::default(),
            video_from: 0,
        }
    }

    /// The model's pictures it draws with.
    pub fn art(&self) -> &Art {
        &self.art
    }

    /// The world the model's next picture draws: on a level with board
    /// art, its bodies a frame late ([`Art::lagged`]); None for the
    /// model's own.
    pub fn shown_world(&mut self, model: &Model) -> Option<gp_sim::World> {
        self.art.lagged(model.world(), &mut self.sprite_lag)
    }

    /// The scene of `w` (the model's world or [`Probe::shown_world`]) as
    /// its animation stands: what its next picture draws.
    pub fn scene_of(&self, model: &Model, w: &gp_sim::World) -> gp_present::Scene {
        world_scene(&self.art, &self.anim, model.spec(), w)
    }
}

impl<O: Shows> Screens<O, Model> for Probe {
    fn model_changed(&mut self, model: &Model, loaded: bool) {
        // As the preview does: a loaded state starts the animation over.
        if loaded {
            self.anim = Animator::new();
        }
        self.anim
            .step(&self.art.present, model.spec(), model.world());
    }

    fn model_events(&mut self, model: &Model, events: &[gp_runtime::Event]) {
        let spec = model.spec();
        let kinds: Vec<(usize, Option<usize>)> = events
            .iter()
            .filter_map(|e| {
                let k = spec.events.iter().position(|n| *n == e.kind)?;
                Some((k, e.entity.map(|i| i as usize)))
            })
            .collect();
        if !kinds.is_empty() {
            self.anim
                .fired_kinds(&self.art.present, spec, model.world(), &kinds);
        }
    }

    fn shots(&mut self, original: &O, model: &Model) -> Result<Option<(Frame, Frame)>, String> {
        let o = original.shown();
        // The model's picture `lag` compared frames ago; none at the start
        // of a run, where the original shows a frame before it.
        self.back.push_back(model_frame_lagged(
            &self.art,
            &self.anim,
            model,
            &mut self.sprite_lag,
        ));
        if self.back.len() <= usize::from(self.opts.lag) {
            if let Some(k) = self.keep.as_mut() {
                k(None);
            }
            return Ok(None);
        }
        while self.back.len() > usize::from(self.opts.lag) + 1 {
            self.back.pop_front();
        }
        let m = self.back.pop_front().expect("a picture was just kept");
        if let Some(k) = self.keep.as_mut() {
            k(Some((&o, &m)));
        }
        Ok(Some((o, m)))
    }

    fn options(&self) -> Options {
        self.opts
    }

    fn animation(&mut self, model: &Model, values: &[(String, i64)]) {
        seed(
            &mut self.anim,
            &self.art.present,
            model.spec(),
            model.world(),
            values,
        );
    }

    fn wants_frame_before_start(&self) -> bool {
        self.art
            .board_art
            .as_ref()
            .is_some_and(gp_look::board::BoardArt::sprites_lag)
    }

    fn before_start(&mut self, before: &gp_sim::World) {
        // The board's sprites on the start frame are the frame before's.
        self.sprite_lag
            .before_start(before.bodies.clone(), Vec::new());
    }

    fn original_stepping(&mut self, original: &mut O) {
        // The frame about to be stepped is the next one.
        if gp_runtime::Runtime::frame(original) + 2 >= self.video_from {
            original.draw();
        }
    }
}

/// The screen measure as the lockstep report gives it: each layer's
/// counts, and each frame's distance and boxes (at most
/// [`gp_interp::screen::BOX_CAP`] a frame).
pub fn json(s: &gp_interp::screen::Screen, frames: &[(u64, u64)]) -> serde_json::Value {
    use serde_json::json;
    let layer = |l: &gp_interp::screen::Layer| {
        let at = |k: Option<usize>| {
            k.and_then(|k| frames.get(k))
                .map(|(m, o)| json!({"frame": m, "original_frame": o}))
        };
        json!({
            "name": l.name,
            "owner": l.owner,
            "tolerance": l.tolerance,
            "within": l.within,
            "skipped": l.skipped,
            "compared": l.frames.len(),
            "max": l.max,
            "first_split": at(l.first_split),
            "first_drift": at(l.first_drift),
            "first_shift": at(l.first_shift),
            "frames": l.frames.iter().map(|f| {
                let mut j = json!({
                    "distance": f.distance(&l.name),
                    "pixels": f.pixels,
                    "boxes": f.regions,
                });
                if f.more > 0 {
                    j["more"] = json!(f.more);
                }
                if let Some(sh) = f.shift {
                    j["shift"] = json!(sh);
                }
                if let Some(n) = f.shifted {
                    j["shifted"] = json!(n);
                }
                j
            }).collect::<Vec<_>>(),
        })
    };
    json!({
        "visible": s.visible,
        "area": s.area,
        "color": s.color,
        "background": layer(&s.background),
        "sprites": layer(&s.sprites),
    })
}

/// A layer's line for the lockstep report.
pub fn lines(s: &gp_interp::screen::Screen, frames: &[(u64, u64)], from: u64) -> Vec<String> {
    let sc = gp_interp::screen::score(s, frames, from);
    sc.says.iter().map(|l| format!("screen: {l}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An arcade model's body goes where the MCR board draws a sprite whose
    /// bytes are its position, its picture doubled: a 16x16 box at x 53,
    /// y 191 covers the 32x32 pixels from (100, 100), where gp-arcade's
    /// own test draws a sprite with those bytes. An NES lift has no board.
    #[test]
    fn an_arcade_body_lands_where_the_board_draws_its_sprite() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join(gp_interp::lifted::MAP_FILE);
        let mut present = Present::default();
        present.screen.size = [512, 480];
        present.frames = vec![vec![0]];
        let pics = vec![Some(Image {
            w: 16,
            h: 16,
            px: vec![[200, 0, 0, 255]; 256],
        })];
        std::fs::write(&map, "schema = 1\nsource = \"cart\"\n").unwrap();
        assert!(Board::of(dir.path(), &present, &mut pics.clone(), false).is_none());
        std::fs::write(
            &map,
            gp_assets::arcade::mcr_91490_map("cab", "Cab", &["cab"]),
        )
        .unwrap();
        let mut pics = pics;
        let board = Board::of(dir.path(), &present, &mut pics, false).expect("an arcade lift");
        assert_eq!(pics.len(), 2);
        let mut w = gp_sim::World::default();
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            ..Default::default()
        });
        let mut scene = gp_present::Scene {
            bodies: vec![Some(gp_present::Draw {
                pic: 0,
                x: 53,
                y: 191,
                flip_x: false,
                flip_y: false,
            })],
            ..Default::default()
        };
        board.place(&mut scene, &w);
        let f = raster::draw(&present, &w, &pics, &scene, &["hero".into()], &[]);
        assert_eq!(f.things[0].rect, [100, 100, 32, 32]);
        let at = |x: usize, y: usize| f.sprite[y * 512 + x];
        assert!(at(100, 100) && at(131, 131));
        assert!(!at(99, 100) && !at(100, 99) && !at(132, 131) && !at(131, 132));
    }

    /// The same made-up scene, once with its body at the sprite RAM's
    /// bytes (53, 191) and once in the board's own units (50, 50) with a
    /// mapping that says `board_units`: the same frame, pixel for pixel.
    /// In the units, the level picture (256 by 240, a grid of 8) is
    /// doubled too, so it fills the board's screen.
    #[test]
    fn a_body_in_board_units_lands_where_its_bytes_would() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(gp_interp::lifted::MAP_FILE),
            gp_assets::arcade::mcr_91490_map("cab", "Cab", &["cab"]),
        )
        .unwrap();
        let mut present = Present::default();
        present.screen.size = [512, 480];
        present.frames = vec![vec![0]];
        let body = Image {
            w: 16,
            h: 16,
            px: vec![[200, 0, 0, 255]; 256],
        };
        let frame = |x: i64, y: i64, units: bool| {
            let mut pics = vec![Some(body.clone())];
            let board = Board::of(dir.path(), &present, &mut pics, units).unwrap();
            let mut w = gp_sim::World::default();
            w.bodies.push(gp_sim::world::Body {
                x: gp_sim::Fx::from_int(x),
                y: gp_sim::Fx::from_int(y),
                ..Default::default()
            });
            let mut scene = gp_present::Scene {
                bodies: vec![Some(gp_present::Draw {
                    pic: 0,
                    x,
                    y,
                    flip_x: false,
                    flip_y: false,
                })],
                ..Default::default()
            };
            board.place(&mut scene, &w);
            raster::draw(&present, &w, &pics, &scene, &["hero".into()], &[])
        };
        let (raw, units) = (frame(53, 191, false), frame(50, 50, true));
        assert_eq!(units.things[0].rect, [100, 100, 32, 32]);
        assert_eq!(raw.things[0].rect, units.things[0].rect);
        assert!(raw.rgb == units.rgb && raw.sprite == units.sprite);
        // A level picture of 256 by 240 units covers the 512 by 480 screen.
        let mut pics = vec![
            Some(body.clone()),
            Some(Image {
                w: 256,
                h: 240,
                px: vec![[0, 0, 90, 255]; 256 * 240],
            }),
        ];
        let board = Board::of(dir.path(), &present, &mut pics, true).unwrap();
        let mut scene = gp_present::Scene {
            level: Some(1),
            ..Default::default()
        };
        let w = gp_sim::World::default();
        board.place(&mut scene, &w);
        let f = raster::draw(&present, &w, &pics, &scene, &[], &[]);
        assert_eq!(f.rgb[479 * 512 + 511], [0, 0, 90]);
    }
}
