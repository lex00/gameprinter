//! A large-art look's built stage painted offline, as the page paints it
//! (scripts/web/page/preview.js, `paintStage`): the backdrop's gradient from
//! top to bottom, then each draw in order, the last on top: a piece's part
//! scaled into its box, mirrored where it is flipped, its brightness by its
//! shade, cut to its clip; the backdrop again over a backdrop draw's box. An
//! arcade game's room (`#+ room`) is such a stage, so a tool that draws a
//! theme's frame without the page (`gp theme look coverage --look`) draws
//! the room as the person sees it, where it drew a flat colour.

use std::collections::BTreeMap;

use gp_present::art::stage::{Stage, StageSrc};
use gp_theme::pix::Rgba;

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
