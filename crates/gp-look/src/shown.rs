//! A game shown in a large-art look with no page: the frame the page draws
//! ([`gp_present::art::Painter::frame_by`], what `gp_web`'s `art_frame`
//! hands the browser), its state kept from tick to tick as the page keeps
//! it, painted by [`crate::paint`]. `run_preview`'s picture and `gp theme
//! video --theme` draw with it (GitHub issue 369).
//!
//! A look's scenes (`#+ scene`), which the page plays over a held game, are
//! not here, nor is the page's smaller picture of a look drawn below its
//! own scale: this one samples the pictures at the scale it paints.

use std::path::{Path, PathBuf};

use gp_present::art::{Art, ArtRules, Painter, Region, cmp_holds};
use gp_present::looks::{LOOK_FILE, Look};
use gp_present::view::{SUB, Viewer};
use gp_present::{Animator, Present};
use gp_sim::{Event, Spec, World};
use gp_theme::pix::Rgba;

use crate::paint::{Pictures, draws};

/// The folder of a large-art look, where its look.txt is: `dir` itself, its
/// `theme/`, or the one its same_as.toml points at. None for any other
/// folder (a theme of `theme.toml` too).
#[must_use]
pub fn look_dir(dir: &Path) -> Option<PathBuf> {
    let has =
        |d: &Path| d.join(LOOK_FILE).is_file() && !d.join(gp_theme::format::THEME_FILE).is_file();
    if has(dir) {
        return Some(dir.to_owned());
    }
    if has(&dir.join("theme")) {
        return Some(dir.join("theme"));
    }
    let text = std::fs::read_to_string(dir.join(gp_theme::same_as::SAME_AS_FILE)).ok()?;
    let t: toml::Table = text.parse().ok()?;
    let target = dir.join(t.get("theme")?.as_str()?);
    has(&target).then_some(target)
}

/// The large-art looks in a game's `themes/` folder, by name, each with
/// the folder its look.txt is in.
#[must_use]
pub fn looks_in(themes: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let dir = look_dir(&e.path())?;
            Some((e.file_name().to_string_lossy().into_owned(), dir))
        })
        .collect();
    out.sort();
    out
}

/// A run of a game drawn in a large-art look.
pub struct LookShown {
    present: Present,
    art: Art,
    pics: Pictures,
    anim: Animator,
    viewer: Viewer,
    painter: Painter,
    /// Picture pixels to a game pixel.
    scale: u32,
    /// The look's title, as its look.txt gives it.
    pub title: String,
}

impl LookShown {
    /// The look in `dir` ([`look_dir`]) over the game `game` draws, painted
    /// at the scale the page draws it, made smaller while its longer side
    /// is over `most` pixels. `regions` are the stage's, as the game's
    /// level kit names them.
    pub fn open(
        dir: &Path,
        game: &crate::present::Art,
        regions: &[Region],
        most: u32,
    ) -> Result<Self, String> {
        let read = |f: &str| {
            std::fs::read_to_string(dir.join(f))
                .map_err(|e| format!("{}: {e}", dir.join(f).display()))
        };
        let look = Look::read(&read(LOOK_FILE)?).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = look
            .art
            .ok_or_else(|| format!("{}'s {LOOK_FILE} names no art file", dir.display()))?;
        let at = |e: String| format!("{}: {e}", dir.join(&file).display());
        let present = game.present.clone();
        let mut art = Art::new(ArtRules::read(&read(&file)?).map_err(at)?, &present).map_err(at)?;
        art.set_regions(&present, regions);
        let fonts: Vec<(String, String)> = art
            .rules
            .typeface
            .fonts
            .iter()
            .map(|f| (f.name.clone(), f.file.clone()))
            .collect();
        for (name, f) in fonts {
            let path = dir.join(&f);
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            art.set_font(&name, gp_present::font::Font::read(&bytes)?)?;
        }
        let mut own = game.decoded()?;
        for n in art.stage_levels(&present) {
            if let Some(p) = own.get(n as usize).and_then(Option::as_ref) {
                art.build_stage(&present, n, p.width as usize, p.height as usize, &p.pixels)?;
            }
        }
        // After the stages, which are built from the pictures as they are.
        for sky in art.skies(&present) {
            if let Some(Some(p)) = own.get_mut(sky.pic as usize) {
                sky.clear(&mut p.pixels, p.width as usize);
            }
        }
        let [_, _, w, h] = present.screen.visible();
        let mut scale = art.rules.drawn_scale().max(1);
        while scale > 1 && w.max(h) * scale > most {
            scale -= 1;
        }
        art.canvas = Some(scale);
        let mut viewer = Viewer::default();
        // A look of its own pictures says whether the console's sprite
        // limit holds.
        viewer.options.sprite_limit &= art.rules.limit;
        Ok(Self {
            pics: Pictures::new(dir).with_own(own),
            present,
            art,
            anim: Animator::new(),
            viewer,
            painter: Painter::new(),
            scale,
            title: look.title,
        })
    }

    /// The picture's size in its pixels.
    #[must_use]
    pub fn size(&self) -> [u32; 2] {
        let [_, _, w, h] = self.present.screen.visible();
        [w * self.scale, h * self.scale]
    }

    /// Picture pixels to a game pixel.
    #[must_use]
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// Follows a tick: the world after it and the events it fired.
    pub fn step(&mut self, spec: &Spec, world: &World, events: &[Event]) {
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

    /// The frame of the last tick, painted.
    pub fn frame(&mut self, spec: &Spec, world: &World) -> Rgba {
        let p = &self.present;
        let scene = self.anim.scene(p, spec, world);
        let framed = self.viewer.frame(p, spec, world, &scene, SUB);
        let fields = |i: usize, f: &str| gp_interp::state::body_field(spec, world, i, f);
        let f = self.painter.frame_by(
            &self.art,
            p,
            &framed,
            p.screen.visible()[3],
            &holds(spec, world),
            &fields,
        );
        let mut img = Rgba::new(f.size[0] * self.scale, f.size[1] * self.scale);
        let [r, g, b] = f.clear;
        img.pixels.fill([r, g, b, 255]);
        draws(
            &mut img,
            [0, 0],
            i64::from(self.scale),
            &f.draws,
            &self.art,
            f.backdrop,
            &mut self.pics,
        );
        img
    }

    /// Whether the look has scenes, which only the page plays.
    #[must_use]
    pub fn has_scenes(&self) -> bool {
        !self.art.rules.scenes.is_empty()
    }

    /// The look's pictures that couldn't be read, of those drawn so far.
    #[must_use]
    pub fn missing(&self) -> Vec<String> {
        self.pics.missing(&self.art)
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
