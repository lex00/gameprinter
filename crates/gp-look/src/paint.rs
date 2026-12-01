//! A large-art look's built stage painted offline, as the page paints it
//! (scripts/web/page/preview.js, `paintStage`): the backdrop's gradient from
//! top to bottom, then each draw in order, the last on top: a piece's part
//! scaled into its box, mirrored where it is flipped, its brightness by its
//! shade, cut to its clip; the backdrop again over a backdrop draw's box. An
//! arcade game's room (`#+ room`) is such a stage, so a tool that draws a
//! theme's frame without the page (`gp theme look coverage --look`) draws
//! the room as the person sees it, where it drew a flat colour.
//!
//! A frame's draws over a stage are painted here too ([`draws`]), and a
//! room the theme builds beside the board's own screen with no game played
//! ([`room`], for `gp theme look coverage --rooms`), so a theme's rooms are
//! seen before anyone plays them (row room-preview-offline). A frame's
//! pictures are sampled to the nearest pixel, where the page smooths them,
//! and a draw's `cut` (the console's sprite limit) is not left out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gp_present::art::room::Cells;
use gp_present::art::stage::{Stage, StageSrc};
use gp_present::art::{ART_SUB, Art, ArtDraw, Of, Src};
use gp_theme::pix::Rgba;

use crate::board::{BoardArt, BoardTheme, BuiltRoom};

/// A theme's pictures as its draws name them, each read from the theme's
/// folder once (`files`, by [`Art::files`] number; None for one that
/// won't read), and each stage or room it built painted once (`stages`,
/// by its picture's number).
pub struct Pictures {
    dir: PathBuf,
    files: BTreeMap<u32, Option<Rgba>>,
    stages: BTreeMap<u32, Option<Rgba>>,
}

impl Pictures {
    /// The pictures of the theme whose `art.txt` is in `dir` (its files
    /// are named from there).
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Pictures {
            dir: dir.to_owned(),
            files: BTreeMap::new(),
            stages: BTreeMap::new(),
        }
    }

    /// File `n` of the look, read the first time it is asked for.
    fn file(&mut self, art: &Art, n: u32) -> Option<&Rgba> {
        let dir = &self.dir;
        self.files
            .entry(n)
            .or_insert_with(|| {
                art.files
                    .get(n as usize)
                    .and_then(|f| Rgba::load(&dir.join(f)).ok())
            })
            .as_ref()
    }

    /// The stage or room built over picture `pic`, painted ([`stage`]), if
    /// the look built one.
    fn stage(&mut self, art: &Art, pic: u32) -> Option<&Rgba> {
        if !self.stages.contains_key(&pic) {
            let painted = art.stage(pic).map(|st| {
                let pieces: BTreeMap<u32, Rgba> = stage_pieces(st)
                    .into_iter()
                    .filter_map(|p| Some((p, self.file(art, p)?.clone())))
                    .collect();
                stage(st, &pieces)
            });
            self.stages.insert(pic, painted);
        }
        self.stages.get(&pic).and_then(Option::as_ref)
    }
}

/// `c` over the pixel at (x, y), `alpha` (0 to 255) of it.
fn blend(img: &mut Rgba, x: i64, y: i64, c: [u8; 3], alpha: u32) {
    if x < 0 || y < 0 || alpha == 0 {
        return;
    }
    let (x, y) = (x as u32, y as u32);
    if x >= img.width || y >= img.height {
        return;
    }
    let under = img.get(x, y);
    let mix = |n: u8, o: u8| ((u32::from(n) * alpha + u32::from(o) * (255 - alpha)) / 255) as u8;
    img.set(
        x,
        y,
        [
            mix(c[0], under[0]),
            mix(c[1], under[1]),
            mix(c[2], under[2]),
            255,
        ],
    );
}

/// The colour `at` of `n` steps from `top` to `bottom`.
fn between(top: [u8; 3], bottom: [u8; 3], at: i64, n: i64) -> [u8; 3] {
    let n = n.max(1);
    let at = at.clamp(0, n);
    let mix = |a: u8, b: u8| (i64::from(a) + (i64::from(b) - i64::from(a)) * at / n) as u8;
    [
        mix(top[0], bottom[0]),
        mix(top[1], bottom[1]),
        mix(top[2], bottom[2]),
    ]
}

/// A frame's draws painted onto `img`, `scale` of its pixels to a game
/// pixel and the window's top left at `origin` (its pixels): each of the
/// look's pictures (`Src::Art`) and each stage or room it built
/// (`Src::Stage`, painted once) over its box, mirrored as the draw has it
/// and cut to its `clip`, `alpha` of it over what is under it; a fill's
/// colour; the backdrop's gradient (`backdrop`, the frame's). The game's
/// own pictures (`Src::Own`, `Src::Tint`) are the caller's, who paints the
/// board's picture where it falls among them.
pub fn draws(
    img: &mut Rgba,
    origin: [i64; 2],
    scale: i64,
    list: &[ArtDraw],
    art: &Art,
    backdrop: Option<([u8; 3], [u8; 3], i64, i64)>,
    pics: &mut Pictures,
) {
    let px = |v: i64| v * scale / ART_SUB;
    let (iw, ih) = (i64::from(img.width), i64::from(img.height));
    for d in list {
        let b = [origin[0] + px(d.x), origin[1] + px(d.y), px(d.w), px(d.h)];
        if b[2] <= 0 || b[3] <= 0 {
            continue;
        }
        // The box cut to the clip and the picture.
        let [mut x0, mut y0, mut x1, mut y1] = [b[0], b[1], b[0] + b[2], b[1] + b[3]];
        if let Some([cx, cy, cw, ch]) = d.clip {
            let [cx, cy] = [origin[0] + px(cx), origin[1] + px(cy)];
            x0 = x0.max(cx);
            y0 = y0.max(cy);
            x1 = x1.min(cx + px(cw));
            y1 = y1.min(cy + px(ch));
        }
        let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(iw), y1.min(ih));
        let alpha = u32::from(d.alpha);
        match d.src {
            Src::Fill(c) => {
                for y in y0..y1 {
                    for x in x0..x1 {
                        blend(img, x, y, c, alpha);
                    }
                }
                continue;
            }
            Src::Backdrop => {
                if let Some((top, bottom, t0, t1)) = backdrop {
                    let (t0, t1) = (origin[1] + px(t0), origin[1] + px(t1));
                    for y in y0..y1 {
                        let c = between(top, bottom, y - t0, t1 - t0);
                        for x in x0..x1 {
                            blend(img, x, y, c, alpha);
                        }
                    }
                }
                continue;
            }
            _ => {}
        }
        let pic = match d.src {
            Src::Art(n) => pics.file(art, n),
            Src::Stage(l) => pics.stage(art, l),
            _ => None,
        };
        let Some(p) = pic else {
            continue;
        };
        let (pw, ph) = (i64::from(p.width), i64::from(p.height));
        for y in y0..y1 {
            let mut sy = (y - b[1]) * ph / b[3];
            if d.flip_y {
                sy = ph - 1 - sy;
            }
            for x in x0..x1 {
                let mut sx = (x - b[0]) * pw / b[2];
                if d.flip_x {
                    sx = pw - 1 - sx;
                }
                let c = p.get(sx.clamp(0, pw - 1) as u32, sy.clamp(0, ph - 1) as u32);
                blend(img, x, y, [c[0], c[1], c[2]], u32::from(c[3]) * alpha / 255);
            }
        }
    }
}

/// A screen as the board draws its tile layer, from its cells (each
/// cell's pixels in its tile's colours, mirrored as the board mirrors it),
/// `scale` of the picture's pixels to a game pixel.
#[must_use]
pub fn screen(cells: &Cells, scale: i64) -> Rgba {
    let cell = cells.size * scale.max(1);
    let mut img = Rgba::new(
        (cells.cols as i64 * cell) as u32,
        (cells.rows as i64 * cell) as u32,
    );
    for (i, c) in cells.cells.iter().enumerate() {
        // The tile's pixels, n by n.
        let n = (c.colors.len() as f64).sqrt() as i64;
        if n == 0 {
            continue;
        }
        let (cx, cy) = (
            (i % cells.cols) as i64 * cell,
            (i / cells.cols) as i64 * cell,
        );
        for y in 0..cell {
            for x in 0..cell {
                let (mut tx, mut ty) = (x * n / cell, y * n / cell);
                if c.flip[0] {
                    tx = n - 1 - tx;
                }
                if c.flip[1] {
                    ty = n - 1 - ty;
                }
                let [r, g, b] = c.colors[(ty * n + tx) as usize];
                img.set((cx + x) as u32, (cy + y) as u32, [r, g, b, 255]);
            }
        }
    }
    img
}

/// A room the theme built (`#+ room`), painted offline as the page shows
/// it on game frame `frame` with none of the game's bodies: the board's
/// own screen on the left, the room on the right, both at the room's
/// stage scale. The right is the room's stage ([`stage`], as `gp theme
/// look coverage --look` paints it), then its sliding pieces (`#+
/// room_scroll`) and its changing ones (`#+ room_react`) as that frame
/// shows them, a `room_react_when` test holding for no counter. None for a
/// screen the board shows no cells of, or a room not built.
pub fn room(
    board: &BoardArt,
    theme: &BoardTheme,
    built: &BuiltRoom,
    frame: u64,
    pics: &mut Pictures,
) -> Option<Rgba> {
    let cells = board.screen_cells(&built.screen)?;
    let st = theme.art.stage(built.pic)?;
    let (scale, size) = (st.scale.max(1), st.size);
    let own = screen(&cells, scale);
    let (w, h) = (own.width, own.height);
    let mut img = Rgba::new(w * 2, h);
    for y in 0..h {
        for x in 0..w {
            img.set(x, y, own.get(x, y));
            img.set(w + x, y, [0, 0, 0, 255]);
        }
    }
    let mut list = vec![ArtDraw {
        src: Src::Stage(built.pic),
        x: 0,
        y: 0,
        w: size[0] * ART_SUB,
        h: size[1] * ART_SUB,
        flip_x: false,
        flip_y: false,
        alpha: 255,
        cut: Vec::new(),
        clip: None,
        of: Of::Level,
    }];
    list.extend(theme.art.moving_draws(built.pic, frame, [0, 0], None));
    list.extend(
        theme
            .art
            .live_draws(built.pic, frame, [0, 0], None, |_, _, _| false),
    );
    draws(
        &mut img,
        [i64::from(w), 0],
        scale,
        &list,
        &theme.art,
        None,
        pics,
    );
    Some(img)
}

/// The pieces' numbers a stage's draws paint (its [`StageSrc::Piece`]s), each
/// once: what a caller loads before [`stage`].
#[must_use]
pub fn stage_pieces(st: &Stage) -> Vec<u32> {
    let mut out: Vec<u32> = st
        .draws
        .iter()
        .filter_map(|d| match d.src {
            StageSrc::Piece(p) => Some(p),
            StageSrc::Backdrop => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The backdrop's colour on row `y` of `h`: the gradient from `top` at the
/// top edge to `bottom` at the bottom edge, at the row's middle.
fn backdrop_row([top, bottom]: [[u8; 3]; 2], y: u32, h: u32) -> [u8; 4] {
    let t = (f64::from(y) + 0.5) / f64::from(h.max(1));
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
    [
        mix(top[0], bottom[0]),
        mix(top[1], bottom[1]),
        mix(top[2], bottom[2]),
        255,
    ]
}

/// Stage `st` painted at its own pixels (its size times its scale), each
/// piece's art by its number in `pieces` (a piece not there draws nothing).
#[must_use]
pub fn stage(st: &Stage, pieces: &BTreeMap<u32, Rgba>) -> Rgba {
    let s = st.scale.max(1);
    let (cw, ch) = (
        (st.size[0] * s).max(1) as u32,
        (st.size[1] * s).max(1) as u32,
    );
    let mut img = Rgba::new(cw, ch);
    for y in 0..ch {
        let c = backdrop_row(st.backdrop, y, ch);
        for x in 0..cw {
            img.set(x, y, c);
        }
    }
    for d in &st.draws {
        if d.w <= 0 || d.h <= 0 {
            continue;
        }
        // The box, cut to the clip and the canvas.
        let (mut x0, mut y0, mut x1, mut y1) = (d.x, d.y, d.x + d.w, d.y + d.h);
        if let Some([cx, cy, cw, ch]) = d.clip {
            x0 = x0.max(cx);
            y0 = y0.max(cy);
            x1 = x1.min(cx + cw);
            y1 = y1.min(cy + ch);
        }
        let (x0, y0) = (x0.max(0), y0.max(0));
        let (x1, y1) = (x1.min(i64::from(cw)), y1.min(i64::from(ch)));
        match d.src {
            StageSrc::Backdrop => {
                for y in y0..y1 {
                    let c = backdrop_row(st.backdrop, y as u32, ch);
                    for x in x0..x1 {
                        img.set(x as u32, y as u32, c);
                    }
                }
            }
            StageSrc::Piece(p) => {
                let Some(art) = pieces.get(&p) else { continue };
                let (iw, ih) = (f64::from(art.width), f64::from(art.height));
                let sx0 = d.part[0] as f64 * iw / 1000.0;
                let sw = d.part[1] as f64 * iw / 1000.0;
                for y in y0..y1 {
                    let sy = ((y - d.y) as f64 + 0.5) * ih / d.h as f64;
                    for x in x0..x1 {
                        // A flipped draw mirrors the box about its middle.
                        let lx = if d.flip_x {
                            d.w - 1 - (x - d.x)
                        } else {
                            x - d.x
                        };
                        let sx = sx0 + (lx as f64 + 0.5) * sw / d.w as f64;
                        let c = art.get(
                            (sx.floor().max(0.0) as u32).min(art.width.saturating_sub(1)),
                            (sy.floor().max(0.0) as u32).min(art.height.saturating_sub(1)),
                        );
                        if c[3] == 0 {
                            continue;
                        }
                        let shade = |v: u8| (i64::from(v) * d.shade / 1000).clamp(0, 255) as u32;
                        let a = u32::from(c[3]);
                        let under = img.get(x as u32, y as u32);
                        let mix =
                            |n: u8, o: u8| ((shade(n) * a + u32::from(o) * (255 - a)) / 255) as u8;
                        img.set(
                            x as u32,
                            y as u32,
                            [
                                mix(c[0], under[0]),
                                mix(c[1], under[1]),
                                mix(c[2], under[2]),
                                255,
                            ],
                        );
                    }
                }
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::art::stage::StageDraw;

    fn draw(src: StageSrc, x: i64, y: i64, w: i64, h: i64) -> StageDraw {
        StageDraw {
            src,
            part: [0, 1000],
            x,
            y,
            w,
            h,
            flip_x: false,
            shade: 1000,
            clip: None,
        }
    }

    /// A room painted offline as the page paints it: the backdrop's
    /// gradient, a piece scaled into its box, its right half alone where
    /// its part says so, mirrored where flipped, darker by its shade, cut
    /// to its clip, and the backdrop again over a backdrop draw (row
    /// coverage-rooms-and-text).
    #[test]
    fn a_stage_is_painted_as_the_page_paints_it() {
        // A 2 by 1 piece: red left, blue right.
        let mut piece = Rgba::new(2, 1);
        piece.set(0, 0, [255, 0, 0, 255]);
        piece.set(1, 0, [0, 0, 255, 255]);
        let pieces: BTreeMap<u32, Rgba> = [(3, piece)].into();
        let mut flipped = draw(StageSrc::Piece(3), 0, 2, 4, 2);
        flipped.flip_x = true;
        let mut half = draw(StageSrc::Piece(3), 4, 0, 4, 2);
        half.part = [500, 500];
        let mut dark = draw(StageSrc::Piece(3), 4, 2, 4, 2);
        dark.shade = 500;
        dark.clip = Some([4, 2, 2, 2]);
        let st = Stage {
            size: [4, 3],
            scale: 2,
            backdrop: [[0, 0, 0], [0, 240, 0]],
            draws: vec![
                draw(StageSrc::Piece(3), 0, 0, 4, 2),
                flipped,
                half,
                dark,
                draw(StageSrc::Backdrop, 0, 0, 1, 1),
                // A piece the caller has no art for draws nothing.
                draw(StageSrc::Piece(9), 0, 4, 8, 2),
            ],
            ..Stage::default()
        };
        assert_eq!(stage_pieces(&st), [3, 9]);
        let img = stage(&st, &pieces);
        assert_eq!((img.width, img.height), (8, 6));
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        // The piece scaled into its box, then flipped below it.
        assert_eq!(
            (img.get(1, 1), img.get(2, 1), img.get(1, 3), img.get(2, 3)),
            (red, blue, blue, red)
        );
        // Its right half alone over the whole box.
        assert_eq!((img.get(4, 0), img.get(7, 1)), (blue, blue));
        // Half as bright, cut to the clip: right of it the backdrop.
        assert_eq!(img.get(4, 3), [127, 0, 0, 255]);
        let row = |y: u32| backdrop_row(st.backdrop, y, 6);
        assert_eq!(img.get(6, 3), row(3));
        // The backdrop again over its draw's box, and under no piece.
        assert_eq!(img.get(0, 0), row(0));
        assert_eq!(img.get(3, 5), row(5));
        assert!(
            row(0)[1] < row(5)[1],
            "the gradient runs to the bottom colour"
        );
    }
}
