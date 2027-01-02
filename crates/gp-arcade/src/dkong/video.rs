// license:BSD-3-Clause
// copyright-holders:Couriersud, Aaron Giles, Nicola Salmoria
//
// A port of the picture of MAME's dkong2b machine (the TKG-04 board):
// src/mame/nintendo/dkong_v.cpp (Couriersud: dkong2b_palette,
// dkong_bg_tile_info, draw_sprites, screen_update_dkong) and the gfx
// layouts of dkong.cpp, with the parts of src/emu it leans on:
// video/resnet.cpp (Couriersud: compute_res_net, compute_res_net_all),
// src/lib/util/palette.cpp (Aaron Giles: normalize_range), screen.cpp
// (Aaron Giles: update_partial, reset_partial_updates, update_quads),
// tilemap.cpp (Aaron Giles: the flipped map) and drawgfx.cpp (Nicola
// Salmoria, Aaron Giles: the layout decode and transpen).

//! The TKG-04 board's picture, as MAME draws it.
//!
//! MAME's driver asks the screen for a partial update at the start of
//! every line, so each line is drawn from video RAM, sprite RAM and the
//! latches as they are when the beam gets there; what is left of the frame
//! is drawn at VBLANK. [`Screen`] keeps the screen device's books for
//! that, and [`draw`] is the driver's screen_update for a band of lines.

use crate::attotime::Attotime;
use crate::state::{Reader, Writer};

use super::{HEIGHT, Timing, VBEND, VBSTART, WIDTH};

/// The characters: 256 of 8 by 8.
pub const CHARS: usize = 256;
/// The sprite pictures: 128 of 16 by 16.
pub const SPRITES: usize = 128;
/// The bytes of gfx1 and gfx2 the board has.
pub const GFX1_LEN: usize = 0x1000;
pub const GFX2_LEN: usize = 0x2000;
/// The hardware buffers this many sprites for a line.
pub const SPRITES_PER_LINE: usize = 16;

/// The graphics ROMs decoded and the PROMs turned into colours: what never
/// changes while the machine runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfx {
    /// 64 pixels a character, rows from the top, each 0 to 3.
    pub chars: Vec<u8>,
    /// 256 pixels a sprite, rows from the top, each 0 to 3.
    pub sprites: Vec<u8>,
    /// The 256 pens as 0xRRGGBB.
    pub palette: [u32; 256],
    /// v-5e: the colour code of each column of each four rows.
    pub color_codes: [u8; 256],
}

impl Gfx {
    /// From the regions as the set loads them: gfx1 (two planes of 0x800),
    /// gfx2 (two planes, each a left and a right half of 0x800) and the
    /// PROMs (c-2k, c-2j, v-5e).
    pub fn decode(gfx1: &[u8], gfx2: &[u8], proms: &[u8]) -> Self {
        let mut color_codes = [0; 256];
        color_codes.copy_from_slice(&proms[0x200..0x300]);
        Self {
            chars: decode_chars(&gfx1[..GFX1_LEN]),
            sprites: decode_sprites(&gfx2[..GFX2_LEN]),
            palette: dkong2b_palette(proms),
            color_codes,
        }
    }
}

/// A bit of a region, counted as gfx_layout does: bit 0 is a byte's
/// highest.
fn bit(region: &[u8], n: usize) -> u8 {
    (region[n / 8] >> (7 - n % 8)) & 1
}

/// gfx_8x8x2_planar: the planes at RGN_FRAC(1,2) and 0, the first the
/// high bit.
fn decode_chars(region: &[u8]) -> Vec<u8> {
    let half = region.len() * 8 / 2;
    let mut out = vec![0; CHARS * 64];
    for (i, px) in out.iter_mut().enumerate() {
        let (c, y, x) = (i / 64, i / 8 % 8, i % 8);
        let at = c * 64 + y * 8 + x;
        *px = bit(region, half + at) << 1 | bit(region, at);
    }
    out
}

/// dkong.cpp's spritelayout: the planes at RGN_FRAC(1,2) and 0, columns 8
/// to 15 a quarter of the region on, 16 bytes a sprite.
fn decode_sprites(region: &[u8]) -> Vec<u8> {
    let half = region.len() * 8 / 2;
    let quarter = region.len() * 8 / 4;
    let mut out = vec![0; SPRITES * 256];
    for (i, px) in out.iter_mut().enumerate() {
        let (c, y, x) = (i / 256, i / 16 % 16, i % 16);
        let at = c * 128 + y * 8 + if x < 8 { x } else { quarter + x - 8 };
        *px = bit(region, half + at) << 1 | bit(region, at);
    }
    out
}

// --- resnet.cpp -----------------------------------------------------------

const TTL_VOL: f64 = 0.05;
const TTL_VOH: f64 = 4.0;

/// A channel of a res_net_info whose options are VCC_5V, VBIAS_5V,
/// VIN_MB7052 (a TTL output) and MONITOR_SANYO_EZV20, as all of this
/// board's are.
struct Channel {
    /// RES_NET_AMP_DARLINGTON, or RES_NET_AMP_EMITTER.
    darlington: bool,
    r_bias: f64,
    /// The resistors, lowest bit first.
    r: &'static [f64],
}

const DKONG_NET: [Channel; 3] = [
    Channel {
        darlington: true,
        r_bias: 470.0,
        r: &[1000.0, 470.0, 220.0],
    },
    Channel {
        darlington: true,
        r_bias: 470.0,
        r: &[1000.0, 470.0, 220.0],
    },
    Channel {
        darlington: false,
        r_bias: 680.0,
        r: &[470.0, 220.0],
    },
];

const DKONG_NET_BCK: [Channel; 3] = [
    Channel {
        darlington: true,
        r_bias: 470.0,
        r: &[],
    },
    Channel {
        darlington: true,
        r_bias: 470.0,
        r: &[],
    },
    Channel {
        darlington: false,
        r_bias: 680.0,
        r: &[],
    },
];

/// compute_res_net, in its order and its doubles.
fn compute_res_net(inputs: u8, ch: &Channel) -> i32 {
    let mut r_total: f64 = 0.0;
    let mut v: f64 = 0.0;
    let v_bias: f64 = 5.0;
    let vcc: f64 = 5.0;
    let (v_ol, v_oh, ttl_h_res) = (TTL_VOL, TTL_VOH, 50.0);
    let mut open_col = false;
    // The channel's amplifier: the global one is USE_GLOBAL.
    let (minout, cut): (f64, f64) = if ch.darlington {
        (0.7, 0.0)
    } else {
        (0.0, 0.7)
    };

    // The low inputs.
    for (i, &r) in ch.r.iter().enumerate() {
        let level = (inputs >> i) & 1;
        if r != 0.0 && level == 0 {
            r_total += 1.0 / r;
            v += v_ol / r;
        }
    }
    // rBias; there is no rGnd.
    if ch.r_bias != 0.0 {
        r_total += 1.0 / ch.r_bias;
        v += v_bias / ch.r_bias;
    }
    // A TTL output above vOH neither sinks nor sources.
    if v / r_total > v_oh {
        open_col = true;
    }
    // The high inputs.
    for (i, &r) in ch.r.iter().enumerate() {
        let level = (inputs >> i) & 1;
        if r != 0.0 && level != 0 && !open_col {
            r_total += 1.0 / (r + ttl_h_res);
            v += v_oh / (r + ttl_h_res);
        }
    }
    r_total = 1.0 / r_total;
    v *= r_total;
    v = minout.max(v - cut);
    // RES_NET_MONITOR_SANYO_EZV20.
    v = vcc - v;
    v = (0.0f64).max(v - 0.7);
    v = v.min(vcc - 2.0 * 0.7);
    v /= vcc - 1.4;
    v *= vcc;
    (v * 255.0 / vcc + 0.4) as i32
}

/// dkong_state::dkong2b_palette: compute_res_net_all with
/// dkong_decode_info, the tri-stated black, then normalize_range(0, 255).
pub fn dkong2b_palette(proms: &[u8]) -> [u32; 256] {
    let mut rgb = [[0u8; 3]; 256];
    for (i, c) in rgb.iter_mut().enumerate() {
        let (lo, hi) = (proms[i], proms[i + 256]);
        let t = [(hi >> 1) & 7, ((hi << 2) & 4) | ((lo >> 2) & 3), lo & 3];
        for k in 0..3 {
            c[k] = compute_res_net(t[k], &DKONG_NET[k]) as u8;
        }
    }
    // NOR => CS=1 => tri-state => real black.
    for c in rgb.iter_mut().step_by(4) {
        for k in 0..3 {
            c[k] = compute_res_net(1, &DKONG_NET_BCK[k]) as u8;
        }
    }
    normalize_range(&mut rgb);
    let mut out = [0; 256];
    for (o, c) in out.iter_mut().zip(rgb) {
        *o = u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]);
    }
    out
}

/// palette_t::normalize_range over all the entries, to 0 and 255.
fn normalize_range(rgb: &mut [[u8; 3]]) {
    let luma = |c: &[u8; 3]| 299 * i32::from(c[0]) + 587 * i32::from(c[1]) + 114 * i32::from(c[2]);
    let (mut ymin, mut ymax) = (1000 * 255, 0);
    for c in rgb.iter() {
        ymin = ymin.min(luma(c));
        ymax = ymax.max(luma(c));
    }
    let (tmin, tmax) = (0, 255);
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    for c in rgb.iter_mut() {
        let y = luma(c);
        let u = (i32::from(c[2]) - y / 1000) * 492 / 1000;
        let v = (i32::from(c[0]) - y / 1000) * 877 / 1000;
        // MAME divides by zero when every colour is as bright as every
        // other; an ARM gives 0 for that, and so does this.
        let target = tmin
            + ((y - ymin) * (tmax - tmin + 1))
                .checked_div(ymax - ymin)
                .unwrap_or(0);
        *c = [
            clamp(target + 1140 * v / 1000),
            clamp(target - 395 * u / 1000 - 581 * v / 1000),
            clamp(target + 2032 * u / 1000),
        ];
    }
}

// --- dkong_v.cpp ------------------------------------------------------------

/// What the driver's screen_update reads besides the graphics.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub video_ram: &'a [u8; 0x400],
    pub sprite_ram: &'a [u8; 0x400],
    pub flip: bool,
    pub sprite_bank: u8,
    pub palette_bank: u8,
}

/// screen_update_dkong for the lines `min_y..=max_y` (screen lines, 16 to
/// 239), into `bitmap`: a pen a pixel, [`WIDTH`] by [`HEIGHT`], its first
/// row line 16.
pub fn draw(gfx: &Gfx, src: Source, min_y: i32, max_y: i32, bitmap: &mut [u8]) {
    draw_tilemap(gfx, src, min_y, max_y, bitmap);
    draw_sprites(gfx, src, min_y, max_y, bitmap, None);
}

/// [`draw`], and in `mask` (a byte a pixel, as `bitmap`) which of the
/// band's pixels a sprite drew: 1, and 0 where the characters show.
pub fn draw_masked(
    gfx: &Gfx,
    src: Source,
    min_y: i32,
    max_y: i32,
    bitmap: &mut [u8],
    mask: &mut [u8],
) {
    draw_tilemap(gfx, src, min_y, max_y, bitmap);
    let band = (min_y - VBEND as i32) as usize * WIDTH..(max_y + 1 - VBEND as i32) as usize * WIDTH;
    mask[band].fill(0);
    draw_sprites(gfx, src, min_y, max_y, bitmap, Some(mask));
}

/// The 32 by 32 map of characters (dkong_bg_tile_info), opaque; flipped,
/// it turns about the middle of the visible area, which is its own.
fn draw_tilemap(gfx: &Gfx, src: Source, min_y: i32, max_y: i32, bitmap: &mut [u8]) {
    for y in min_y..=max_y {
        let row = &mut bitmap[(y - VBEND as i32) as usize * WIDTH..][..WIDTH];
        for (x, px) in row.iter_mut().enumerate() {
            let (mx, my) = if src.flip {
                (255 - x, 255 - y as usize)
            } else {
                (x, y as usize)
            };
            let tile = my / 8 * 32 + mx / 8;
            let code = usize::from(src.video_ram[tile]);
            let color = (gfx.color_codes[tile % 32 + 32 * (tile / 32 / 4)] & 0x0f)
                + 0x10 * (src.palette_bank & 3);
            *px = (color & 0x3f) << 2 | gfx.chars[code * 64 + my % 8 * 8 + mx % 8];
        }
    }
}

/// dkong_state::draw_sprites, with mask_bank 0x40 and shift_bits 1. The
/// sprites are those of the band's last line, as the hardware would pick
/// them for it: at most 16, in sprite RAM's order. Each is drawn whole,
/// clipped to the band, and again wrapped round in x and in y.
fn draw_sprites(
    gfx: &Gfx,
    src: Source,
    min_y: i32,
    max_y: i32,
    bitmap: &mut [u8],
    mut mask: Option<&mut [u8]>,
) {
    let mut scanline_vf = (max_y - 1) & 0xff;
    let scanline = max_y & 0xff;
    let add_x = 0xf7;
    let add_y = if src.flip {
        scanline_vf ^= 0xff;
        0xf7
    } else {
        0xf9
    };
    let base = usize::from(src.sprite_bank & 1) << 9;
    let mut num = 0;
    for s in src.sprite_ram[base..base + 0x200].as_chunks::<4>().0 {
        if num >= SPRITES_PER_LINE {
            break;
        }
        let y = i32::from(s[0]);
        if (y + add_y + 1 + scanline_vf) & 0xf0 != 0xf0 {
            continue;
        }
        let code = usize::from(s[1] & 0x7f) + (usize::from(s[2] & 0x40) << 1);
        let color = (s[2] & 0x0f) + 16 * (src.palette_bank & 3);
        let mut flipx = s[2] & 0x80 != 0;
        let flipy = s[1] & 0x80 != 0;
        let mut x = (i32::from(s[3]) + add_x + 1) & 0xff;
        if src.flip {
            x = (x ^ 0xff) - 15;
            flipx = !flipx;
        }
        let y = scanline - ((y + add_y + 1 + scanline_vf) & 0x0f);
        let wrap_x = if src.flip { x + 256 } else { x - 256 };
        for (x, y) in [(x, y), (wrap_x, y), (x, y - 256)] {
            transpen(
                gfx,
                code,
                color,
                flipx,
                flipy,
                x,
                y,
                min_y,
                max_y,
                bitmap,
                mask.as_deref_mut(),
            );
        }
        num += 1;
    }
}

/// gfx_element::transpen of a sprite with pen 0 clear, clipped to the
/// screen's columns and the band's lines.
#[allow(clippy::too_many_arguments)]
fn transpen(
    gfx: &Gfx,
    code: usize,
    color: u8,
    flipx: bool,
    flipy: bool,
    x: i32,
    y: i32,
    min_y: i32,
    max_y: i32,
    bitmap: &mut [u8],
    mut mask: Option<&mut [u8]>,
) {
    let pic = &gfx.sprites[code % SPRITES * 256..][..256];
    let base = (color & 0x3f) << 2;
    for j in 0..16 {
        let dy = y + j;
        if dy < min_y || dy > max_y {
            continue;
        }
        let sy = if flipy { 15 - j } else { j } as usize;
        for i in 0..16 {
            let dx = x + i;
            if !(0..WIDTH as i32).contains(&dx) {
                continue;
            }
            let sx = if flipx { 15 - i } else { i } as usize;
            let p = pic[sy * 16 + sx];
            if p != 0 {
                let at = (dy - VBEND as i32) as usize * WIDTH + dx as usize;
                bitmap[at] = base | p;
                if let Some(m) = &mut mask {
                    m[at] = 1;
                }
            }
        }
    }
}

// --- screen.cpp -------------------------------------------------------------

/// The screen device's picture and its partial-update books.
#[derive(Clone)]
pub struct Screen {
    /// m_bitmap: the one being drawn and the one last shown take turns.
    bitmaps: [Vec<u8>; 2],
    /// Beside each bitmap, which of its pixels a sprite drew.
    masks: [Vec<u8>; 2],
    curbitmap: usize,
    /// m_curtexture, once a frame has been shown.
    shown: Option<usize>,
    changed: bool,
    /// m_last_partial_scan: the first line not drawn yet this frame.
    pub last_partial_scan: i32,
    pub last_partial_reset: Attotime,
    pub partial_updates_this_frame: u32,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    pub fn new() -> Self {
        Self {
            bitmaps: [vec![0; WIDTH * HEIGHT], vec![0; WIDTH * HEIGHT]],
            masks: [vec![0; WIDTH * HEIGHT], vec![0; WIDTH * HEIGHT]],
            curbitmap: 0,
            shown: None,
            changed: false,
            last_partial_scan: 0,
            last_partial_reset: Attotime::ZERO,
            partial_updates_this_frame: 0,
        }
    }

    /// screen_device::reset_partial_updates, at line 0.
    pub fn reset_partial_updates(&mut self, now: Attotime) {
        self.last_partial_reset = now;
        self.last_partial_scan = 0;
        self.partial_updates_this_frame = 0;
    }

    /// screen_device::update_partial: draws what is not drawn yet of the
    /// visible lines up to `scanline`, from `src` as it is now. Whether it
    /// drew.
    pub fn update_partial(
        &mut self,
        scanline: i32,
        now: Attotime,
        timing: Timing,
        gfx: &Gfx,
        src: Source,
    ) -> bool {
        // Already rendered this line.
        if scanline < self.last_partial_scan {
            return false;
        }
        // 0.276: already rendered this frame (a caller still in the frame
        // before, after line 0 started). 0.264 has neither the rule nor
        // the time it looks at.
        if timing == Timing::Mame276 && self.last_partial_scan == 0 && self.last_partial_reset > now
        {
            return false;
        }
        let top = (VBEND as i32).max(self.last_partial_scan);
        let bottom = (VBSTART as i32 - 1).min(scanline);
        if top > bottom {
            return false;
        }
        draw_masked(
            gfx,
            src,
            top,
            bottom,
            &mut self.bitmaps[self.curbitmap],
            &mut self.masks[self.curbitmap],
        );
        self.partial_updates_this_frame += 1;
        // screen_update returns 0: the bitmap changed.
        self.changed = true;
        self.last_partial_scan = scanline + 1;
        true
    }

    /// video_manager::frame_update's part in the picture, at VBLANK:
    /// finish_screen_updates draws the rest of the frame, and update_quads
    /// shows the bitmap, if anything was drawn to it, and turns to the
    /// other.
    pub fn frame_update(&mut self, now: Attotime, timing: Timing, gfx: &Gfx, src: Source) {
        self.update_partial(VBSTART as i32 - 1, now, timing, gfx, src);
        if self.changed {
            self.shown = Some(self.curbitmap);
            self.curbitmap = 1 - self.curbitmap;
        }
        self.changed = false;
    }

    /// The picture on show, a pen a pixel, [`WIDTH`] by [`HEIGHT`] as the
    /// board scans it; nothing before the first frame.
    pub fn pens(&self) -> Option<&[u8]> {
        self.shown.map(|i| &self.bitmaps[i][..])
    }

    /// Which pixels of the picture on show a sprite drew, turned as
    /// [`Screen::picture`] is. None before the first frame.
    pub fn sprite_mask(&self) -> Vec<bool> {
        let Some(mask) = self.shown.map(|i| &self.masks[i]) else {
            return vec![false; WIDTH * HEIGHT];
        };
        let mut out = Vec::with_capacity(WIDTH * HEIGHT);
        for y in 0..WIDTH {
            for x in 0..HEIGHT {
                out.push(mask[x * WIDTH + (WIDTH - 1 - y)] != 0);
            }
        }
        out
    }

    /// The picture on show as the cabinet's monitor has it, turned a
    /// quarter (ROT270): [`HEIGHT`] wide and [`WIDTH`] high, 0xRRGGBB, rows
    /// from the top. Black before the first frame.
    pub fn picture(&self, gfx: &Gfx) -> Vec<u32> {
        let Some(pens) = self.pens() else {
            return vec![0; WIDTH * HEIGHT];
        };
        let mut out = Vec::with_capacity(WIDTH * HEIGHT);
        for y in 0..WIDTH {
            for x in 0..HEIGHT {
                out.push(gfx.palette[usize::from(pens[x * WIDTH + (WIDTH - 1 - y)])]);
            }
        }
        out
    }

    pub fn save(&self, w: &mut Writer) {
        w.bytes(&self.bitmaps[0]);
        w.bytes(&self.bitmaps[1]);
        w.bytes(&self.masks[0]);
        w.bytes(&self.masks[1]);
        w.u8(self.curbitmap as u8);
        w.u8(self.shown.map_or(2, |i| i as u8));
        w.bool(self.changed);
        w.i32(self.last_partial_scan);
        w.time(self.last_partial_reset);
        w.u32(self.partial_updates_this_frame);
    }

    pub fn load(&mut self, r: &mut Reader) -> Result<(), String> {
        r.fill(&mut self.bitmaps[0])?;
        r.fill(&mut self.bitmaps[1])?;
        r.fill(&mut self.masks[0])?;
        r.fill(&mut self.masks[1])?;
        self.curbitmap = usize::from(r.u8()? & 1);
        self.shown = match r.u8()? {
            i @ 0..=1 => Some(usize::from(i)),
            _ => None,
        };
        self.changed = r.bool()?;
        self.last_partial_scan = r.i32()?;
        self.last_partial_reset = r.time()?;
        self.partial_updates_this_frame = r.u32()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up graphics: character 1 has pixel value 1 at its top left
    /// and 2 next to it; sprite 1 is value 3 along its top row, value 1
    /// down its left column and value 2 at its bottom right. Made-up
    /// PROMs: all zero.
    fn made_up() -> Gfx {
        let mut gfx1 = vec![0u8; GFX1_LEN];
        gfx1[8] = 0x80; // low plane, char 1, row 0, column 0
        gfx1[0x800 + 8] = 0x40; // high plane, column 1
        let mut gfx2 = vec![0u8; GFX2_LEN];
        // Sprite 1: bytes 16.. of each 0x800 (left then right half, low
        // plane; then the same of the high plane).
        gfx2[16] = 0xff;
        gfx2[0x800 + 16] = 0xff;
        gfx2[0x1000 + 16] = 0xff;
        gfx2[0x1800 + 16] = 0xff;
        for row in 1..16 {
            gfx2[16 + row] = 0x80;
        }
        gfx2[0x1800 + 16 + 15] = 0x01;
        Gfx::decode(&gfx1, &gfx2, &[0; 0x300])
    }

    struct Rams {
        video: [u8; 0x400],
        sprite: [u8; 0x400],
        flip: bool,
    }

    impl Rams {
        fn new() -> Self {
            Self {
                video: [0; 0x400],
                sprite: [0; 0x400],
                flip: false,
            }
        }
        fn src(&self) -> Source<'_> {
            Source {
                video_ram: &self.video,
                sprite_ram: &self.sprite,
                flip: self.flip,
                sprite_bank: 0,
                palette_bank: 0,
            }
        }
        /// A whole frame, a line at a time as the driver's timer asks.
        fn frame(&self, gfx: &Gfx) -> Vec<u8> {
            let mut s = Screen::new();
            let t = Attotime::ZERO;
            s.reset_partial_updates(t);
            for line in 0..VBSTART as i32 {
                s.update_partial(line, t, Timing::Mame276, gfx, self.src());
            }
            s.frame_update(t, Timing::Mame276, gfx, self.src());
            s.pens().unwrap().to_vec()
        }
    }

    fn at(pens: &[u8], x: usize, line: usize) -> u8 {
        pens[(line - 16) * WIDTH + x]
    }

    #[test]
    fn the_layouts_put_the_high_bit_first_and_the_second_plane_low() {
        let g = made_up();
        assert_eq!(&g.chars[64..67], &[1, 2, 0]);
        let s = &g.sprites[256..512];
        assert!(s[..16].iter().all(|&p| p == 3), "the top row, both halves");
        assert_eq!(s[16], 1);
        assert_eq!(s[17], 0);
        assert_eq!(s[15 * 16 + 15], 2);
    }

    #[test]
    fn a_character_lands_at_its_cell_and_turns_with_the_screen() {
        let g = made_up();
        let mut r = Rams::new();
        // Row 5, column 3.
        r.video[5 * 32 + 3] = 1;
        let p = r.frame(&g);
        assert_eq!(at(&p, 24, 40), 1);
        assert_eq!(at(&p, 25, 40), 2);
        assert_eq!(at(&p, 26, 40), 0);
        r.flip = true;
        let p = r.frame(&g);
        assert_eq!(at(&p, 255 - 24, 255 - 40), 1);
        assert_eq!(at(&p, 255 - 25, 255 - 40), 2);
    }

    #[test]
    fn the_picture_is_the_bitmap_a_quarter_turn_round() {
        let g = made_up();
        let mut r = Rams::new();
        r.video[5 * 32 + 3] = 1;
        let mut s = Screen::new();
        assert!(
            s.picture(&g).iter().all(|&c| c == 0),
            "black before a frame"
        );
        s.update_partial(239, Attotime::ZERO, Timing::Mame276, &g, r.src());
        s.frame_update(Attotime::ZERO, Timing::Mame276, &g, r.src());
        let pic = s.picture(&g);
        assert_eq!(pic.len(), 224 * 256);
        // Bitmap (24, line 40) is 24 lines down from line 16: column 24
        // of the turned picture, 255 - 24 rows down.
        assert_eq!(pic[(255 - 24) * HEIGHT + 24], g.palette[1]);
        assert_eq!(pic[(255 - 25) * HEIGHT + 24], g.palette[2]);
    }

    /// A sprite whose top row is on `line`, unflipped screen.
    fn sprite(r: &mut Rams, slot: usize, x: u8, line: u8, byte1: u8, byte2: u8) {
        // x = (byte3 + 0xf8) & 0xff; the row on a line is
        // (byte0 + 0xf9 + line) & 0xf, 0 on the first.
        let y = 0xf0u8.wrapping_sub(0xf9).wrapping_sub(line);
        r.sprite[slot * 4..slot * 4 + 4].copy_from_slice(&[y, byte1, byte2, x.wrapping_add(8)]);
    }

    #[test]
    fn a_sprite_is_drawn_with_pen_0_clear_and_flipped_either_way() {
        let g = made_up();
        let mut r = Rams::new();
        r.video.fill(1);
        sprite(&mut r, 0, 100, 50, 1, 0x05);
        let p = r.frame(&g);
        // Colour 5: pens 20 to 23.
        assert_eq!(at(&p, 100, 50), 23);
        assert_eq!(at(&p, 115, 50), 23);
        assert_eq!(at(&p, 100, 65), 21);
        assert_eq!(at(&p, 115, 65), 22);
        // Clear: the character shows (column 104 is a cell's first).
        assert_eq!(at(&p, 104, 56), 1);
        assert_eq!(at(&p, 116, 50), 0);
        assert_eq!(at(&p, 100, 49), 0);
        assert_eq!(at(&p, 100, 66), 0);
        // Flipped in x (byte 2 bit 7) and in y (byte 1 bit 7).
        sprite(&mut r, 0, 100, 50, 0x81, 0x85);
        let p = r.frame(&g);
        assert_eq!(at(&p, 100, 50), 22);
        assert_eq!(at(&p, 115, 50), 21);
        assert_eq!(at(&p, 107, 65), 23);
        assert_eq!(at(&p, 100, 51), 0);
    }

    #[test]
    fn a_sprite_off_the_right_edge_comes_back_on_the_left() {
        let g = made_up();
        let mut r = Rams::new();
        sprite(&mut r, 0, 250, 50, 1, 0);
        let p = r.frame(&g);
        assert_eq!(at(&p, 255, 50), 3);
        assert_eq!(at(&p, 0, 50), 3);
        assert_eq!(at(&p, 9, 50), 3);
        assert_eq!(at(&p, 10, 50), 0);
    }

    #[test]
    fn a_line_shows_sixteen_sprites_and_no_more() {
        let g = made_up();
        let mut r = Rams::new();
        for slot in 0..17 {
            sprite(&mut r, slot, 8 * slot as u8, 50, 1, 0);
        }
        // One more, first in sprite RAM's order after those, on other lines.
        sprite(&mut r, 17, 8 * 16, 80, 1, 0);
        let p = r.frame(&g);
        assert_eq!(at(&p, 8 * 15 + 15, 50), 3, "the sixteenth");
        assert_eq!(at(&p, 8 * 16 + 15, 50), 0, "the seventeenth");
        assert_eq!(at(&p, 8 * 16 + 15, 80), 3);
    }

    #[test]
    fn a_line_is_drawn_from_the_memory_of_its_moment() {
        let g = made_up();
        let mut r = Rams::new();
        let mut s = Screen::new();
        let t = Attotime::ZERO;
        s.reset_partial_updates(t);
        for line in 0..100 {
            s.update_partial(line, t, Timing::Mame276, &g, r.src());
        }
        assert_eq!(s.last_partial_scan, 100);
        assert_eq!(s.partial_updates_this_frame, 84);
        r.video.fill(1);
        assert!(
            !s.update_partial(99, t, Timing::Mame276, &g, r.src()),
            "drawn already"
        );
        s.frame_update(t, Timing::Mame276, &g, r.src());
        let p = s.pens().unwrap();
        assert_eq!(at(p, 0, 96), 0);
        assert_eq!(at(p, 0, 104), 1);
        // 0.276 only: a call from before line 0's reset draws nothing.
        s.reset_partial_updates(Attotime::new(1, 0));
        assert!(!s.update_partial(20, t, Timing::Mame276, &g, r.src()));
        assert!(s.update_partial(20, t, Timing::Mame264, &g, r.src()));
    }

    #[test]
    fn the_palette_of_made_up_proms() {
        // All zero: every input low, the brightest the network gives, and
        // black where the PROMs are tri-stated.
        let p = dkong2b_palette(&[0; 0x300]);
        assert_eq!(p[0], 0);
        assert_eq!(p[4], 0);
        // (The stretch to 0..255 goes through YUV and back in whole
        // numbers, so white comes out a shade off.)
        assert_eq!(p[1], 0xfe_fcff);
        assert_eq!(p[255], p[1]);
        // All ones: every input high, which is black, like the tri-stated.
        let p = dkong2b_palette(&[0xff; 0x300]);
        assert!(p.iter().all(|&c| c == 0));
        // The network itself, before the range is stretched.
        assert_eq!(compute_res_net(7, &DKONG_NET[0]), 0);
        assert_eq!(compute_res_net(1, &DKONG_NET_BCK[2]), 0);
        let all_low = compute_res_net(0, &DKONG_NET[0]);
        let one_high = compute_res_net(4, &DKONG_NET[0]);
        assert!(all_low > one_high && one_high > 0, "{all_low} {one_high}");
    }

    #[test]
    fn the_books_survive_a_snapshot() {
        let g = made_up();
        let mut r = Rams::new();
        r.video.fill(1);
        let mut s = Screen::new();
        s.update_partial(30, Attotime::ZERO, Timing::Mame276, &g, r.src());
        let mut w = Writer::default();
        s.save(&mut w);
        let mut back = Screen::new();
        back.load(&mut Reader::new(&w.out)).unwrap();
        assert_eq!(back.last_partial_scan, 31);
        assert_eq!(back.bitmaps, s.bitmaps);
        assert!(back.changed && back.shown.is_none());
    }

    #[test]
    fn the_mask_marks_what_a_sprite_drew_and_nothing_else() {
        let gfx = made_up();
        let mut r = Rams::new();
        r.video.fill(1);
        // Sprite 1 somewhere on the screen.
        r.sprite[0..4].copy_from_slice(&[0x80, 0x01, 0x00, 0x80]);
        let mut bitmap = vec![0u8; WIDTH * HEIGHT];
        let mut plain = bitmap.clone();
        let mut mask = vec![9u8; WIDTH * HEIGHT];
        for y in VBEND as i32..VBSTART as i32 {
            draw_masked(&gfx, r.src(), y, y, &mut bitmap, &mut mask);
            draw(&gfx, r.src(), y, y, &mut plain);
        }
        assert_eq!(bitmap, plain);
        let marked = mask.iter().filter(|&&m| m == 1).count();
        // The top row of 16, the left column's other 15 and the corner.
        assert_eq!(marked, 16 + 15 + 1);
        assert!(mask.iter().all(|&m| m <= 1));
        // Without the sprite nothing is marked.
        r.sprite[0..4].fill(0);
        for y in VBEND as i32..VBSTART as i32 {
            draw_masked(&gfx, r.src(), y, y, &mut bitmap, &mut mask);
        }
        assert!(mask.iter().all(|&m| m == 0));
    }
}
