//! Pictures made smaller than their box times the scale (GitHub issue 448):
//! a `#+ made_at PERCENT ENTITY [NAME...]` line of art.txt says a
//! sequence's pictures are made at a part of it, for a body never drawn
//! larger (`gp_present::art::plays`). `gp theme build` holds each such file
//! to that size, and `--resize --write` makes it so: a picture made
//! smaller is the mean of the pixels each new one covers, weighted by
//! their alpha, and is written in the format it had.

use gp_theme::pix::Rgba;

/// A box's side in the look's pixels at `percent` of it, to the nearest
/// pixel and never none.
pub(super) fn part(side: u32, percent: u32) -> u32 {
    ((u64::from(side) * u64::from(percent) + 50) / 100).max(1) as u32
}

/// `p` at `to`, no larger either way: each pixel the mean of those it
/// covers, a colour counted by its alpha so a clear pixel's colour never
/// reaches an edge.
pub(super) fn shrunk(p: &Rgba, to: [u32; 2]) -> Rgba {
    let mut out = Rgba::new(to[0], to[1]);
    let edge = |v: u32, of: u32, to: u32| (u64::from(v) * u64::from(of) / u64::from(to)) as u32;
    for y in 0..to[1] {
        let (y0, y1) = (edge(y, p.height, to[1]), edge(y + 1, p.height, to[1]));
        for x in 0..to[0] {
            let (x0, x1) = (edge(x, p.width, to[0]), edge(x + 1, p.width, to[0]));
            let (mut sum, mut alpha, mut n) = ([0u64; 3], 0u64, 0u64);
            for sy in y0..y1.max(y0 + 1) {
                for sx in x0..x1.max(x0 + 1) {
                    let c = p.get(sx, sy);
                    let a = u64::from(c[3]);
                    for k in 0..3 {
                        sum[k] += u64::from(c[k]) * a;
                    }
                    alpha += a;
                    n += 1;
                }
            }
            if alpha > 0 {
                let c = sum.map(|s| ((s + alpha / 2) / alpha) as u8);
                out.set(x, y, [c[0], c[1], c[2], ((alpha + n / 2) / n) as u8]);
            }
        }
    }
    out
}

/// `img` as the file it replaces was kept: a WebP for a WebP, at
/// `quality`, else a PNG.
pub(super) fn kept_as(before: &[u8], img: &Rgba, quality: u8) -> Result<Vec<u8>, String> {
    if Rgba::is_webp(before) {
        img.webp(quality)
    } else {
        Ok(img.png())
    }
}
