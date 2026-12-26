//! Text pixel art (`.pix`), so a theme's small restyled assets diff and
//! review in git like the rest of the repo. A file is:
//!
//! ```text
//! pix 1
//! size 16 16
//! . transparent
//! a #2b1d0e
//! b #f2e6c8
//! ................
//! ...aaaa.........
//! ```
//!
//! after the header, one line per color (a single character other than a
//! space, then `transparent` or `#rrggbb`), then `height` rows of `width`
//! characters. Lines starting with `#` are comments.

use crate::color::Rgb;

/// An RGBA picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 4]>,
}

impl Rgba {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0; 4]; (width * height) as usize],
        }
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize]
        } else {
            [0; 4]
        }
    }

    pub fn set(&mut self, x: u32, y: u32, c: [u8; 4]) {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize] = c;
        }
    }

    /// The picture as a PNG.
    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("PNG header into memory");
            w.write_image_data(self.pixels.as_flattened())
                .expect("PNG data into memory");
            w.finish().expect("PNG end into memory");
        }
        out
    }

    /// Reads an 8-bit RGBA or RGB PNG. A theme may keep its pictures as
    /// WebP ([`Rgba::webp`]), so bytes that begin as one are read as one:
    /// every reader of a theme's picture reads either.
    pub fn from_png(bytes: &[u8]) -> Result<Self, String> {
        Self::read(bytes)
    }

    fn png_only(bytes: &[u8]) -> Result<Self, String> {
        let dec = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut r = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; r.output_buffer_size().ok_or("PNG too large")?];
        let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
        if info.bit_depth != png::BitDepth::Eight {
            return Err("a theme's PNG is 8 bits a channel".into());
        }
        let px: Vec<[u8; 4]> = match info.color_type {
            png::ColorType::Rgba => buf[..info.buffer_size()].as_chunks::<4>().0.to_vec(),
            png::ColorType::Rgb => buf[..info.buffer_size()]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| [c[0], c[1], c[2], 255])
                .collect(),
            other => return Err(format!("a theme's PNG is RGB or RGBA, not {other:?}")),
        };
        Ok(Self {
            width: info.width,
            height: info.height,
            pixels: px,
        })
    }

    /// Whether the bytes are a WebP file, by their first twelve.
    pub fn is_webp(bytes: &[u8]) -> bool {
        bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
    }

    /// Whether the bytes are a WebP file whose colour is lossy: one made
    /// again from it would lose twice.
    pub fn is_lossy(bytes: &[u8]) -> bool {
        Self::is_webp(bytes)
            && image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))
                .is_ok_and(|mut d| d.is_lossy())
    }

    /// Reads a still WebP, lossy or lossless, with or without alpha. The
    /// decoder gives libwebp's own pixels (its fancy upsampling), which is
    /// what a browser's gives: the two painters see one picture.
    pub fn from_webp(bytes: &[u8]) -> Result<Self, String> {
        let mut d =
            image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        if d.is_animated() {
            return Err("a theme's WebP is one still picture".into());
        }
        let (width, height) = d.dimensions();
        let mut buf = vec![0; d.output_buffer_size().ok_or("WebP too large")?];
        d.read_image(&mut buf).map_err(|e| e.to_string())?;
        let pixels = if d.has_alpha() {
            buf.as_chunks::<4>().0.to_vec()
        } else {
            buf.as_chunks::<3>()
                .0
                .iter()
                .map(|c| [c[0], c[1], c[2], 255])
                .collect()
        };
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Reads a theme's picture, a PNG or a WebP, by its first bytes.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if Self::is_webp(bytes) {
            Self::from_webp(bytes)
        } else {
            Self::png_only(bytes)
        }
    }

    /// The picture as a lossy WebP at `quality` (0 to 100), its alpha kept
    /// exactly. `cwebp` (libwebp's own encoder) makes it, so it must be
    /// installed.
    pub fn webp(&self, quality: u8) -> Result<Vec<u8>, String> {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        let mut child = Command::new("cwebp")
            .args(["-quiet", "-q", &quality.min(100).to_string()])
            .args(["-alpha_q", "100", "-o", "-", "--", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!("cwebp, which makes a WebP picture, could not be run ({e}): install libwebp's tools (brew install webp, apt install webp)")
            })?;
        let png = self.png();
        let mut stdin = child.stdin.take().expect("piped");
        let feed = std::thread::spawn(move || stdin.write_all(&png));
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let fed = feed.join().map_err(|_| "cwebp's input stopped")?;
        if !out.status.success() || !Self::is_webp(&out.stdout) {
            return Err(format!(
                "cwebp made no picture: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        fed.map_err(|e| e.to_string())?;
        Ok(out.stdout)
    }

    /// Reads a `.pix` file by its extension, and any other as a PNG or a
    /// WebP by its first bytes.
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = if path.extension().is_some_and(|e| e == "pix") {
            std::str::from_utf8(&bytes)
                .map_err(|e| e.to_string())
                .and_then(parse)
        } else {
            Self::read(&bytes)
        };
        r.map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The width and height of a file that [`Rgba::load`] would read, from
    /// a PNG's or a WebP's header alone: no pixel is decoded, so a PNG
    /// whose header is good and whose data is not still has a size.
    pub fn size_of(path: &std::path::Path) -> Result<(u32, u32), String> {
        use std::io::{Read as _, Seek as _};
        if path.extension().is_some_and(|e| e == "pix") {
            return Self::load(path).map(|i| (i.width, i.height));
        }
        let at = |e: String| format!("{}: {e}", path.display());
        let mut file = std::fs::File::open(path).map_err(|e| at(e.to_string()))?;
        let mut head = [0; 12];
        let n = file.read(&mut head).map_err(|e| at(e.to_string()))?;
        file.rewind().map_err(|e| at(e.to_string()))?;
        if Self::is_webp(&head[..n]) {
            return image_webp::WebPDecoder::new(std::io::BufReader::new(file))
                .map(|d| d.dimensions())
                .map_err(|e| at(e.to_string()));
        }
        let r = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .map_err(|e| at(e.to_string()))?;
        match r.output_color_type() {
            (png::ColorType::Rgba | png::ColorType::Rgb, png::BitDepth::Eight) => {}
            (png::ColorType::Rgba | png::ColorType::Rgb, _) => {
                return Err(at("a theme's PNG is 8 bits a channel".into()));
            }
            (other, _) => return Err(at(format!("a theme's PNG is RGB or RGBA, not {other:?}"))),
        }
        let i = r.info();
        Ok((i.width, i.height))
    }
}

/// Whether a file's name is a theme picture's that [`Rgba::load`] reads by
/// its bytes: a `.png` or a `.webp`.
pub fn names_picture(file: &str) -> bool {
    file.ends_with(".png") || file.ends_with(".webp")
}

/// The media type of a theme picture's bytes, by their first ones.
pub fn media_type(bytes: &[u8]) -> &'static str {
    if Rgba::is_webp(bytes) {
        "image/webp"
    } else {
        "image/png"
    }
}

/// Parses `.pix` text.
pub fn parse(text: &str) -> Result<Rgba, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.starts_with('#') && !l.trim().is_empty());
    let (_, head) = lines.next().ok_or("empty pix file")?;
    if head.trim() != "pix 1" {
        return Err("a pix file starts with `pix 1`".into());
    }
    let (n, size) = lines.next().ok_or("no size line")?;
    let dims: Vec<u32> = size
        .strip_prefix("size ")
        .ok_or(format!("line {}: `size W H`", n + 1))?
        .split_whitespace()
        .map(|w| w.parse().map_err(|_| format!("line {}: `{w}`", n + 1)))
        .collect::<Result<_, _>>()?;
    let [w, h] = dims[..] else {
        return Err(format!("line {}: `size W H`", n + 1));
    };
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return Err(format!("size {w} {h} isn't 1 to 512 each way"));
    }
    let mut keys: Vec<(char, [u8; 4])> = Vec::new();
    let mut img = Rgba::new(w, h);
    let mut y = 0;
    for (n, l) in lines {
        let mut chars = l.chars();
        let first = chars.next().expect("not empty");
        let rest = chars.as_str();
        // Rows have no spaces (no key is a space), so a line with one is a color.
        if y == 0 && rest.starts_with(' ') {
            let v = rest.trim();
            let c = if v == "transparent" {
                [0, 0, 0, 0]
            } else {
                let Rgb([r, g, b]) = Rgb::parse(v).map_err(|e| format!("line {}: {e}", n + 1))?;
                [r, g, b, 255]
            };
            if keys.iter().any(|(k, _)| *k == first) {
                return Err(format!("line {}: `{first}` has two colors", n + 1));
            }
            keys.push((first, c));
            continue;
        }
        if y >= h {
            return Err(format!("line {}: more than {h} rows", n + 1));
        }
        if l.chars().count() != w as usize {
            return Err(format!("line {}: a row is {w} characters", n + 1));
        }
        for (x, ch) in l.chars().enumerate() {
            let c = keys
                .iter()
                .find(|(k, _)| *k == ch)
                .ok_or(format!("line {}: `{ch}` has no color", n + 1))?
                .1;
            img.set(x as u32, y, c);
        }
        y += 1;
    }
    if y != h {
        return Err(format!("{y} rows, not {h}"));
    }
    Ok(img)
}

/// Writes a picture as `.pix`: colors by first use, `.` transparent.
pub fn write(img: &Rgba, comment: &str) -> Result<String, String> {
    const KEYS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut colors: Vec<[u8; 4]> = Vec::new();
    for p in &img.pixels {
        let p = if p[3] == 0 { [0; 4] } else { *p };
        if p[3] != 0 && p[3] != 255 {
            return Err("pix holds opaque or transparent pixels only".into());
        }
        if p[3] == 255 && !colors.contains(&p) {
            colors.push(p);
        }
    }
    if colors.len() > KEYS.len() {
        return Err(format!("{} colors; pix holds {}", colors.len(), KEYS.len()));
    }
    let key = |p: [u8; 4]| -> char {
        if p[3] == 0 {
            '.'
        } else {
            let i = colors.iter().position(|c| *c == p).expect("listed");
            KEYS.as_bytes()[i] as char
        }
    };
    let mut out = String::from("pix 1\n");
    for l in comment.lines() {
        out.push_str(&format!("# {l}\n"));
    }
    out.push_str(&format!(
        "size {} {}\n. transparent\n",
        img.width, img.height
    ));
    for (i, c) in colors.iter().enumerate() {
        out.push_str(&format!(
            "{} {}\n",
            KEYS.as_bytes()[i] as char,
            Rgb([c[0], c[1], c[2]])
        ));
    }
    for y in 0..img.height {
        let row: String = (0..img.width).map(|x| key(img.get(x, y))).collect();
        out.push_str(&row);
        out.push('\n');
    }
    Ok(out)
}

/// A `.pix` file as color indices, for a tiles slot's restyle: `.` (or any
/// transparent color) is index 0, and the other colors are 1, 2 and 3 in
/// the order their lines come. Returns the width, the height and a byte
/// a pixel.
pub fn indexed(text: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let mut lines = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty());
    if lines.next().map(str::trim) != Some("pix 1") {
        return Err("a .pix file starts with `pix 1`".into());
    }
    let size = lines.next().ok_or("no size line")?;
    let f: Vec<&str> = size.split_whitespace().collect();
    let (w, h) = match f.as_slice() {
        ["size", w, h] => (
            w.parse::<u32>().map_err(|_| "a bad width")?,
            h.parse::<u32>().map_err(|_| "a bad height")?,
        ),
        _ => return Err("the second line is `size W H`".into()),
    };
    let mut index = std::collections::BTreeMap::new();
    let mut next = 1u8;
    let mut rows = Vec::new();
    for l in lines {
        let mut cs = l.chars();
        let c = cs.next().unwrap_or(' ');
        let rest = cs.as_str();
        if rows.is_empty() && rest.starts_with(' ') {
            let v = rest.trim();
            if v == "transparent" {
                index.insert(c, 0);
            } else {
                if next > 3 {
                    return Err(
                        "a tiles slot's .pix has at most three colors and transparent".into(),
                    );
                }
                index.insert(c, next);
                next += 1;
            }
            continue;
        }
        rows.push(l);
    }
    if rows.len() != h as usize {
        return Err(format!("{} rows, not {h}", rows.len()));
    }
    let mut px = Vec::with_capacity((w * h) as usize);
    for (y, r) in rows.iter().enumerate() {
        if r.chars().count() != w as usize {
            return Err(format!("row {y} isn't {w} wide"));
        }
        for c in r.chars() {
            px.push(
                *index
                    .get(&c)
                    .ok_or(format!("`{c}` isn't a color of the file"))?,
            );
        }
    }
    Ok((w, h, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file's size comes from its header: the size `load` gives, and
    /// still a size for a PNG whose data is cut short, which `load` does
    /// not read.
    #[test]
    fn a_files_size_is_read_from_its_header() {
        let d = tempfile::tempdir().unwrap();
        let mut img = Rgba::new(7, 3);
        img.set(1, 1, [9, 8, 7, 255]);
        let (png, pix, cut) = (
            d.path().join("a.png"),
            d.path().join("a.pix"),
            d.path().join("cut.png"),
        );
        let bytes = img.png();
        std::fs::write(&png, &bytes).unwrap();
        std::fs::write(&pix, write(&img, "made up").unwrap()).unwrap();
        for f in [&png, &pix] {
            let whole = Rgba::load(f).unwrap();
            assert_eq!(Rgba::size_of(f), Ok((whole.width, whole.height)));
            assert_eq!(Rgba::size_of(f), Ok((7, 3)));
        }
        // The end of its data and its last chunk taken away.
        std::fs::write(&cut, &bytes[..bytes.len() - 20]).unwrap();
        assert!(Rgba::load(&cut).is_err());
        assert_eq!(Rgba::size_of(&cut), Ok((7, 3)));
        assert!(Rgba::size_of(&d.path().join("none.png")).is_err());
        std::fs::write(&cut, b"not a picture").unwrap();
        assert!(Rgba::size_of(&cut).is_err());
    }

    #[test]
    fn round_trips() {
        let mut img = Rgba::new(3, 2);
        img.set(0, 0, [255, 0, 0, 255]);
        img.set(2, 1, [0, 0, 255, 255]);
        let text = write(&img, "made up").unwrap();
        assert!(text.starts_with("pix 1\n# made up\nsize 3 2\n"));
        assert_eq!(parse(&text).unwrap(), img);
    }

    #[test]
    fn refuses_bad_rows() {
        assert!(parse("pix 1\nsize 2 1\n. transparent\n...\n").is_err());
        assert!(parse("pix 1\nsize 2 1\n. transparent\nxx\n").is_err());
        assert!(parse("pix 2\nsize 1 1\n").is_err());
    }
}
